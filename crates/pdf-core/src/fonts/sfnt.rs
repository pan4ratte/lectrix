//! TrueType fonts read and subset for embedding (the appearances of form fields, ADR 0038).
//!
//! Only fonts with TrueType outlines (`glyf`) are handled, from a single file or a
//! collection (`ttcf`). A subset keeps the glyphs asked for, the glyphs their composites
//! are built from, and `.notdef`, renumbered from 0 in their original order, so a PDF
//! embeds it as a `CIDFontType2` with `/CIDToGIDMap /Identity` whose CIDs are the new glyph
//! ids. Hinting tables are copied as they are; `cmap`, `name` and the other tables a PDF
//! reader does not use are left out.

use std::collections::BTreeSet;

/// A tag as the font file writes it.
type Tag = [u8; 4];

/// Composite glyph flags (OpenType `glyf`).
const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
const WE_HAVE_A_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

/// Most components followed in one composite chain (a guard against looping files).
const MAX_DEPTH: usize = 16;

/// A face of a TrueType font file.
#[derive(Debug, Clone)]
pub struct Sfnt<'a> {
    data: &'a [u8],
    tables: Vec<(Tag, usize, usize)>,
}

/// What a PDF font descriptor says of a face, in glyph space (1000 units per em).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceMetrics {
    pub bbox: [f64; 4],
    pub ascent: f64,
    pub descent: f64,
    pub cap_height: f64,
    pub italic_angle: f64,
    pub fixed_pitch: bool,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

fn i16_at(d: &[u8], at: usize) -> Option<i16> {
    u16_at(d, at).map(|v| v as i16)
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(at)?,
        *d.get(at + 1)?,
        *d.get(at + 2)?,
        *d.get(at + 3)?,
    ]))
}

fn put_u16(d: &mut [u8], at: usize, v: u16) {
    if let Some(s) = d.get_mut(at..at + 2) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}

fn put_u32(d: &mut [u8], at: usize, v: u32) {
    if let Some(s) = d.get_mut(at..at + 4) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}

/// The OpenType table checksum.
fn checksum(d: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in d.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

impl<'a> Sfnt<'a> {
    /// Face `index` of `data` (0 for a single font); `None` if it is not a TrueType font
    /// with `glyf` outlines that this module can read.
    pub fn parse(data: &'a [u8], index: u32) -> Option<Sfnt<'a>> {
        let start = if data.get(0..4)? == b"ttcf" {
            let count = u32_at(data, 8)?;
            if index >= count {
                return None;
            }
            u32_at(data, 12 + 4 * index as usize)? as usize
        } else if index == 0 {
            0
        } else {
            return None;
        };
        let version = u32_at(data, start)?;
        if version != 0x0001_0000 && version != u32::from_be_bytes(*b"true") {
            return None;
        }
        let count = u16_at(data, start + 4)? as usize;
        let mut tables = Vec::with_capacity(count);
        for i in 0..count {
            let rec = start + 12 + 16 * i;
            let tag: Tag = data.get(rec..rec + 4)?.try_into().ok()?;
            let offset = u32_at(data, rec + 8)? as usize;
            let len = u32_at(data, rec + 12)? as usize;
            if offset.checked_add(len)? > data.len() {
                return None;
            }
            tables.push((tag, offset, len));
        }
        let font = Sfnt { data, tables };
        for needed in [b"head", b"hhea", b"hmtx", b"maxp", b"loca", b"glyf"] {
            font.table(needed)?;
        }
        Some(font)
    }

    fn table(&self, tag: &Tag) -> Option<&'a [u8]> {
        self.tables
            .iter()
            .find(|(t, _, _)| t == tag)
            .map(|&(_, offset, len)| &self.data[offset..offset + len])
    }

    fn glyph_count(&self) -> usize {
        self.table(b"maxp")
            .and_then(|m| u16_at(m, 4))
            .map_or(0, usize::from)
    }

    pub fn units_per_em(&self) -> f64 {
        match self.table(b"head").and_then(|h| u16_at(h, 18)) {
            Some(u) if u > 0 => f64::from(u),
            _ => 1000.0,
        }
    }

    /// Whether the font's license lets it be embedded in a document that can be changed and
    /// subset (`OS/2` `fsType`): not Restricted License (bit 1 alone), Bitmap Embedding Only
    /// (bit 9) or No Subsetting (bit 8). A font without `OS/2` is embeddable.
    pub fn embeddable(&self) -> bool {
        let Some(fs_type) = self.table(b"OS/2").and_then(|t| u16_at(t, 8)) else {
            return true;
        };
        let restricted = fs_type & 0x000F == 0x0002;
        !restricted && fs_type & 0x0300 == 0
    }

    /// The PostScript name (`name` id 6), if the font has one.
    pub fn postscript_name(&self) -> Option<String> {
        let name = self.table(b"name")?;
        let count = u16_at(name, 2)? as usize;
        let strings = u16_at(name, 4)? as usize;
        let mut found = None;
        for i in 0..count {
            let rec = 6 + 12 * i;
            let platform = u16_at(name, rec)?;
            let id = u16_at(name, rec + 6)?;
            if id != 6 {
                continue;
            }
            let len = u16_at(name, rec + 8)? as usize;
            let at = strings + u16_at(name, rec + 10)? as usize;
            let bytes = name.get(at..at + len)?;
            let text = match platform {
                // Unicode and Windows: UTF-16BE.
                0 | 3 => {
                    let units: Vec<u16> = bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|&c| u16::from_be_bytes(c))
                        .collect();
                    String::from_utf16_lossy(&units)
                }
                // Macintosh: the name is ASCII in practice.
                _ => bytes.iter().map(|&b| char::from(b)).collect(),
            };
            let clean: String = text
                .chars()
                .filter(|c| c.is_ascii_graphic() && !"[](){}<>/%".contains(*c))
                .collect();
            if !clean.is_empty() {
                found = Some(clean);
                if platform == 3 {
                    break;
                }
            }
        }
        found
    }

    /// The metrics a font descriptor needs.
    pub fn metrics(&self) -> FaceMetrics {
        let scale = 1000.0 / self.units_per_em();
        let head = self.table(b"head").unwrap_or_default();
        let hhea = self.table(b"hhea").unwrap_or_default();
        let at = |d: &[u8], o: usize| f64::from(i16_at(d, o).unwrap_or(0)) * scale;
        let bbox = [at(head, 36), at(head, 38), at(head, 40), at(head, 42)];
        let ascent = at(hhea, 4);
        let descent = at(hhea, 6);
        let cap_height = match self.table(b"OS/2") {
            Some(os2) if u16_at(os2, 0).unwrap_or(0) >= 2 && os2.len() >= 90 => at(os2, 88),
            _ => ascent,
        };
        let (italic_angle, fixed_pitch) = match self.table(b"post") {
            Some(post) if post.len() >= 16 => (
                f64::from(u32_at(post, 4).unwrap_or(0) as i32) / 65536.0,
                u32_at(post, 12).unwrap_or(0) != 0,
            ),
            _ => (0.0, false),
        };
        FaceMetrics {
            bbox,
            ascent,
            descent,
            cap_height,
            italic_angle,
            fixed_pitch,
        }
    }

    /// The glyph of `c` in the font's Unicode `cmap` (format 12 or 4), if it has one.
    pub fn glyph_index(&self, c: char) -> Option<u16> {
        let cmap = self.table(b"cmap")?;
        let count = u16_at(cmap, 2)? as usize;
        let mut best: Option<(u8, &[u8])> = None;
        for i in 0..count {
            let rec = 4 + 8 * i;
            let platform = u16_at(cmap, rec)?;
            let encoding = u16_at(cmap, rec + 2)?;
            let Some(sub) = cmap.get(u32_at(cmap, rec + 4)? as usize..) else {
                continue;
            };
            let format = u16_at(sub, 0)?;
            // Full Unicode tables before BMP ones.
            let rank = match (platform, encoding, format) {
                (3, 10, 12) | (0, 4 | 6, 12) => 2,
                (3, 1, 4) | (0, 0..=3, 4) => 1,
                _ => continue,
            };
            if best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, sub));
            }
        }
        let (_, sub) = best?;
        let code = u32::from(c);
        let gid = match u16_at(sub, 0)? {
            12 => {
                let groups = u32_at(sub, 12)? as usize;
                let (mut lo, mut hi) = (0usize, groups);
                let mut found = None;
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let at = 16 + 12 * mid;
                    let (start, end) = (u32_at(sub, at)?, u32_at(sub, at + 4)?);
                    if code < start {
                        hi = mid;
                    } else if code > end {
                        lo = mid + 1;
                    } else {
                        found = Some(u32_at(sub, at + 8)? + (code - start));
                        break;
                    }
                }
                u16::try_from(found?).ok()?
            }
            4 => {
                let code = u16::try_from(code).ok()?;
                let seg2 = u16_at(sub, 6)? as usize;
                let ends = 14;
                let starts = 16 + seg2;
                let deltas = starts + seg2;
                let ranges = deltas + seg2;
                let (mut lo, mut hi) = (0usize, seg2 / 2);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if u16_at(sub, ends + 2 * mid)? < code {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                let seg = lo;
                let start = u16_at(sub, starts + 2 * seg)?;
                if seg >= seg2 / 2 || code < start {
                    return None;
                }
                let delta = u16_at(sub, deltas + 2 * seg)?;
                let range = u16_at(sub, ranges + 2 * seg)? as usize;
                if range == 0 {
                    code.wrapping_add(delta)
                } else {
                    let at = ranges + 2 * seg + range + 2 * usize::from(code - start);
                    match u16_at(sub, at)? {
                        0 => 0,
                        g => g.wrapping_add(delta),
                    }
                }
            }
            _ => return None,
        };
        (gid != 0 && usize::from(gid) < self.glyph_count()).then_some(gid)
    }

    /// The advance of glyph `gid`, in ems.
    pub fn advance(&self, gid: u16) -> f64 {
        f64::from(self.h_metric(usize::from(gid)).0) / self.units_per_em()
    }

    /// The bytes of glyph `gid` in `glyf` (empty for a glyph without outline).
    fn glyph(&self, gid: usize) -> Option<&'a [u8]> {
        let long = i16_at(self.table(b"head")?, 50)? == 1;
        let loca = self.table(b"loca")?;
        let glyf = self.table(b"glyf")?;
        let (start, end) = if long {
            (
                u32_at(loca, 4 * gid)? as usize,
                u32_at(loca, 4 * gid + 4)? as usize,
            )
        } else {
            (
                2 * u16_at(loca, 2 * gid)? as usize,
                2 * u16_at(loca, 2 * gid + 2)? as usize,
            )
        };
        if start > end || end > glyf.len() {
            return None;
        }
        Some(&glyf[start..end])
    }

    /// The glyphs composite glyph `data` is built from, with where each id is written.
    fn components(data: &[u8]) -> Vec<(usize, u16)> {
        let mut out = Vec::new();
        if data.len() < 10 || i16_at(data, 0).unwrap_or(0) >= 0 {
            return out;
        }
        let mut at = 10;
        while let (Some(flags), Some(gid)) = (u16_at(data, at), u16_at(data, at + 2)) {
            out.push((at + 2, gid));
            at += 4;
            at += if flags & ARG_1_AND_2_ARE_WORDS != 0 {
                4
            } else {
                2
            };
            if flags & WE_HAVE_A_SCALE != 0 {
                at += 2;
            } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
                at += 4;
            } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
                at += 8;
            }
            if flags & MORE_COMPONENTS == 0 {
                break;
            }
        }
        out
    }

    /// `(advance, left side bearing)` of glyph `gid` in font units.
    fn h_metric(&self, gid: usize) -> (u16, i16) {
        let hmtx = self.table(b"hmtx").unwrap_or_default();
        let long = self
            .table(b"hhea")
            .and_then(|h| u16_at(h, 34))
            .map_or(0, usize::from)
            .max(1);
        if gid < long {
            (
                u16_at(hmtx, 4 * gid).unwrap_or(0),
                i16_at(hmtx, 4 * gid + 2).unwrap_or(0),
            )
        } else {
            (
                u16_at(hmtx, 4 * (long - 1)).unwrap_or(0),
                i16_at(hmtx, 4 * long + 2 * (gid - long)).unwrap_or(0),
            )
        }
    }

    /// A subset with `glyphs` (original ids). Returns the font file and, for each glyph it
    /// keeps in order, its original id: the new id of `old[i]` is `i`. `.notdef` is always
    /// glyph 0.
    pub fn subset(&self, glyphs: &[u16]) -> Option<(Vec<u8>, Vec<u16>)> {
        let count = self.glyph_count();
        let mut keep: BTreeSet<u16> = BTreeSet::new();
        keep.insert(0);
        let mut todo: Vec<(u16, usize)> = glyphs
            .iter()
            .filter(|&&g| usize::from(g) < count)
            .map(|&g| (g, 0))
            .collect();
        while let Some((gid, depth)) = todo.pop() {
            if !keep.insert(gid) && gid != 0 || depth > MAX_DEPTH {
                continue;
            }
            for (_, part) in Self::components(self.glyph(usize::from(gid))?) {
                if usize::from(part) < count && !keep.contains(&part) {
                    todo.push((part, depth + 1));
                }
            }
        }
        let old: Vec<u16> = keep.into_iter().collect();
        let new_id = |g: u16| old.binary_search(&g).ok().map(|i| i as u16);

        let mut glyf = Vec::new();
        let mut loca = Vec::with_capacity(4 * (old.len() + 1));
        let mut hmtx = Vec::with_capacity(4 * old.len());
        for &g in &old {
            loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
            let mut data = self.glyph(usize::from(g))?.to_vec();
            for (at, part) in Self::components(&data.clone()) {
                put_u16(&mut data, at, new_id(part).unwrap_or(0));
            }
            glyf.extend_from_slice(&data);
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
            let (advance, lsb) = self.h_metric(usize::from(g));
            hmtx.extend_from_slice(&advance.to_be_bytes());
            hmtx.extend_from_slice(&lsb.to_be_bytes());
        }
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());

        let n = u16::try_from(old.len()).ok()?;
        let mut head = self.table(b"head")?.to_vec();
        put_u32(&mut head, 8, 0);
        put_u16(&mut head, 50, 1);
        let mut hhea = self.table(b"hhea")?.to_vec();
        put_u16(&mut hhea, 34, n);
        let mut maxp = self.table(b"maxp")?.to_vec();
        put_u16(&mut maxp, 4, n);
        // `post` version 3: the header alone, no glyph names.
        let post = self.table(b"post").filter(|p| p.len() >= 32).map(|p| {
            let mut p = p[..32].to_vec();
            put_u32(&mut p, 0, 0x0003_0000);
            p
        });

        let mut tables: Vec<(Tag, Vec<u8>)> = vec![
            (*b"glyf", glyf),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"loca", loca),
            (*b"maxp", maxp),
        ];
        for tag in [b"cvt ", b"fpgm", b"prep", b"OS/2"] {
            if let Some(t) = self.table(tag) {
                tables.push((*tag, t.to_vec()));
            }
        }
        if let Some(p) = post {
            tables.push((*b"post", p));
        }
        tables.sort_by_key(|(tag, _)| *tag);
        Some((write_sfnt(&tables), old))
    }
}

/// A font file of `tables` (sorted by tag), with checksums and `head`'s adjustment.
fn write_sfnt(tables: &[(Tag, Vec<u8>)]) -> Vec<u8> {
    let count = tables.len() as u16;
    let mut entry_selector = 0u16;
    while (1u16 << (entry_selector + 1)) <= count {
        entry_selector += 1;
    }
    let search_range = (1u16 << entry_selector) * 16;
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&(count * 16 - search_range).to_be_bytes());
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = None;
    for (tag, data) in tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = Some(offset);
        }
        offset += data.len().div_ceil(4) * 4;
    }
    for (_, data) in tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    if let Some(at) = head_at {
        let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        put_u32(&mut out, at + 8, adjustment);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with three glyphs: .notdef, a simple glyph, and a composite of glyph 1.
    pub(crate) fn tiny_font() -> Vec<u8> {
        let simple: Vec<u8> = {
            // One contour, one point (0, 0), flags on-curve with short x and y.
            let mut g = Vec::new();
            for v in [1i16, 0, 0, 10, 10] {
                g.extend_from_slice(&v.to_be_bytes());
            }
            g.extend_from_slice(&0u16.to_be_bytes()); // end point of contour 0
            g.extend_from_slice(&0u16.to_be_bytes()); // instruction length
            g.push(0x01 | 0x10 | 0x20); // on curve, x same, y same
            g
        };
        let composite: Vec<u8> = {
            let mut g = Vec::new();
            for v in [-1i16, 0, 0, 10, 10] {
                g.extend_from_slice(&v.to_be_bytes());
            }
            g.extend_from_slice(&0u16.to_be_bytes()); // flags: byte args, last component
            g.extend_from_slice(&1u16.to_be_bytes()); // glyph 1
            g.extend_from_slice(&[0, 0]);
            g
        };
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in [Vec::new(), simple, composite] {
            loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
            glyf.extend_from_slice(&g);
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
        }
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        let mut head = vec![0u8; 54];
        put_u16(&mut head, 18, 2048);
        put_u16(&mut head, 50, 1);
        let mut hhea = vec![0u8; 36];
        put_u16(&mut hhea, 4, 1900);
        put_u16(&mut hhea, 6, (-500i16) as u16);
        put_u16(&mut hhea, 34, 2);
        let mut maxp = vec![0u8; 6];
        put_u32(&mut maxp, 0, 0x0000_5000);
        put_u16(&mut maxp, 4, 3);
        let mut hmtx = Vec::new();
        for (adv, lsb) in [(500u16, 0i16), (1000, 10)] {
            hmtx.extend_from_slice(&adv.to_be_bytes());
            hmtx.extend_from_slice(&lsb.to_be_bytes());
        }
        hmtx.extend_from_slice(&20i16.to_be_bytes()); // lsb of glyph 2
        // cmap: format 4 maps 'A' to glyph 1 and 'B' to glyph 2; format 12 adds U+1F600.
        let mut f4 = Vec::new();
        for v in [4u16, 32, 0, 4, 4, 1, 0] {
            f4.extend_from_slice(&v.to_be_bytes());
        }
        for v in [0x42u16, 0xFFFF, 0, 0x41, 0xFFFF] {
            f4.extend_from_slice(&v.to_be_bytes()); // ends, pad, starts
        }
        for v in [(1i16 - 0x41) as u16, 1, 0, 0] {
            f4.extend_from_slice(&v.to_be_bytes()); // deltas, range offsets
        }
        let mut f12 = Vec::new();
        f12.extend_from_slice(&12u16.to_be_bytes());
        f12.extend_from_slice(&0u16.to_be_bytes());
        for v in [28u32, 0, 1, 0x1F600, 0x1F600, 2] {
            f12.extend_from_slice(&v.to_be_bytes());
        }
        let mut cmap = Vec::new();
        for v in [0u16, 2, 3, 1] {
            cmap.extend_from_slice(&v.to_be_bytes());
        }
        cmap.extend_from_slice(&20u32.to_be_bytes());
        for v in [3u16, 10] {
            cmap.extend_from_slice(&v.to_be_bytes());
        }
        cmap.extend_from_slice(&(20 + f4.len() as u32).to_be_bytes());
        cmap.extend_from_slice(&f4);
        cmap.extend_from_slice(&f12);
        write_sfnt(&[
            (*b"cmap", cmap),
            (*b"glyf", glyf),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"loca", loca),
            (*b"maxp", maxp),
        ])
    }

    #[test]
    fn subsets_keep_notdef_and_the_parts_of_composites() {
        let data = tiny_font();
        let font = Sfnt::parse(&data, 0).unwrap();
        assert!(font.embeddable());
        assert_eq!(font.units_per_em(), 2048.0);

        let (sub, old) = font.subset(&[2]).unwrap();
        assert_eq!(old, vec![0, 1, 2]);
        let sub_font = Sfnt::parse(&sub, 0).unwrap();
        assert_eq!(sub_font.glyph_count(), 3);
        // The composite now points at the new id of glyph 1 (still 1).
        assert_eq!(Sfnt::components(sub_font.glyph(2).unwrap()), vec![(12, 1)]);
        // Glyph 2 had only a side bearing; it gets the last advance.
        assert_eq!(sub_font.h_metric(2), (1000, 20));
        // The whole file sums to the magic number.
        assert_eq!(checksum(&sub), 0xB1B0_AFBA);

        let (sub, old) = font.subset(&[1]).unwrap();
        assert_eq!(old, vec![0, 1]);
        assert_eq!(Sfnt::parse(&sub, 0).unwrap().glyph_count(), 2);
    }

    #[test]
    fn characters_are_looked_up_in_the_unicode_cmap() {
        let data = tiny_font();
        let font = Sfnt::parse(&data, 0).unwrap();
        // The format 12 table is preferred; it has only U+1F600.
        assert_eq!(font.glyph_index('\u{1F600}'), Some(2));
        assert_eq!(font.glyph_index('A'), None);
        // Without it, the format 4 table answers.
        let mut d = data.clone();
        let cmap = font.tables.iter().find(|(t, _, _)| t == b"cmap").unwrap().1;
        put_u16(&mut d, cmap + 2, 1);
        let font = Sfnt::parse(&d, 0).unwrap();
        assert_eq!(font.glyph_index('A'), Some(1));
        assert_eq!(font.glyph_index('B'), Some(2));
        assert_eq!(font.glyph_index('C'), None);
        assert!((font.advance(1) - 1000.0 / 2048.0).abs() < 1e-9);
    }

    #[test]
    fn metrics_are_scaled_to_a_thousand_units() {
        let data = tiny_font();
        let m = Sfnt::parse(&data, 0).unwrap().metrics();
        assert!((m.ascent - 1900.0 * 1000.0 / 2048.0).abs() < 1e-6);
        assert!((m.descent + 500.0 * 1000.0 / 2048.0).abs() < 1e-6);
        assert_eq!(m.cap_height, m.ascent);
    }

    #[test]
    fn rejects_what_it_cannot_read() {
        assert!(Sfnt::parse(b"OTTO\0\0\0\0\0\0\0\0", 0).is_none());
        assert!(Sfnt::parse(&tiny_font(), 1).is_none());
        assert!(Sfnt::parse(&[], 0).is_none());
    }

    #[test]
    fn restricted_fonts_are_not_embedded() {
        let data = tiny_font();
        let mut font = Sfnt::parse(&data, 0).unwrap();
        let os2_restricted = [0u8, 0, 0, 0, 0, 0, 0, 0, 0, 2];
        let os2_editable = [0u8, 0, 0, 0, 0, 0, 0, 0, 0, 8];
        let os2_no_subset = [0u8, 0, 0, 0, 0, 0, 0, 0, 1, 0];
        for (os2, ok) in [
            (&os2_restricted, false),
            (&os2_editable, true),
            (&os2_no_subset, false),
        ] {
            let mut d = data.clone();
            let at = d.len();
            d.extend_from_slice(os2);
            font.data = Box::leak(d.into_boxed_slice());
            font.tables.retain(|(t, _, _)| t != b"OS/2");
            font.tables.push((*b"OS/2", at, os2.len()));
            assert_eq!(font.embeddable(), ok);
        }
    }
}
