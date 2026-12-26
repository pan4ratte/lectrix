//! AES in CBC mode, for certificate files (`signature::pkcs12`): MuPDF's own, which it
//! decrypts documents with. `ring` offers no CBC.

use mupdf_sys::{fz_aes, fz_aes_crypt_cbc, fz_aes_setkey_dec, fz_aes_setkey_enc};

/// Encrypts or decrypts `data`, whole blocks of 16 bytes, with a key of 16, 24 or 32
/// bytes. `None` if a length doesn't fit.
pub fn aes_cbc(key: &[u8], iv: &[u8; 16], data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let bits = match key.len() {
        16 => 128,
        24 => 192,
        32 => 256,
        _ => return None,
    };
    if !data.len().is_multiple_of(16) {
        return None;
    }
    let mut iv = *iv;
    let mut out = vec![0u8; data.len()];
    // SAFETY: an all-zero `fz_aes` is a valid value of the plain C struct (integers and a
    // pointer), which setting the key fills in. The struct holds a pointer into itself, and
    // it is used here and nowhere else, without being moved in between.
    let mut state: fz_aes = unsafe { std::mem::zeroed() };
    // SAFETY: the key has `bits / 8` bytes, `iv` 16, and `data` and `out` the length given,
    // a multiple of 16; the functions only compute (no context, nothing thrown).
    let ready = unsafe {
        if encrypt {
            fz_aes_setkey_enc(&mut state, key.as_ptr(), bits)
        } else {
            fz_aes_setkey_dec(&mut state, key.as_ptr(), bits)
        }
    };
    if ready == 0 {
        // SAFETY: as above.
        unsafe {
            fz_aes_crypt_cbc(
                &mut state,
                i32::from(encrypt),
                data.len(),
                iv.as_mut_ptr(),
                data.as_ptr(),
                out.as_mut_ptr(),
            );
        }
    }
    // The round keys are the key.
    zeroize::Zeroize::zeroize(&mut state.buf);
    (ready == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_published_example_and_goes_both_ways() {
        // NIST SP 800-38A, F.2.1 (CBC-AES128.Encrypt), its first block.
        let key = [
            0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf,
            0x4f, 0x3c,
        ];
        let iv: [u8; 16] = std::array::from_fn(|i| i as u8);
        let plain = [
            0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93,
            0x17, 0x2a,
        ];
        let coded = aes_cbc(&key, &iv, &plain, true).unwrap();
        assert_eq!(coded[..4], [0x76, 0x49, 0xab, 0xac]);
        assert_eq!(aes_cbc(&key, &iv, &coded, false).unwrap(), plain);

        let long: Vec<u8> = (0..160).collect();
        let key = [9; 32];
        let coded = aes_cbc(&key, &iv, &long, true).unwrap();
        assert_eq!(aes_cbc(&key, &iv, &coded, false).unwrap(), long);
        assert!(aes_cbc(&key[..7], &iv, &long, true).is_none());
        assert!(aes_cbc(&key, &iv, &long[..15], true).is_none());
    }
}
