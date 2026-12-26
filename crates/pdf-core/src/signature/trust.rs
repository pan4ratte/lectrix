//! Who signed: whether a certificate leads to one that is trusted, by the user (their own
//! list) or by the system.

use super::x509::Certificate;

/// The most certificates in a chain.
const MAX_CHAIN: usize = 8;

/// What is known of the identity in a certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    /// It leads to a trusted certificate.
    Trusted,
    /// It leads to one, but it (or one between) was not valid at the time.
    Expired,
    /// Its issuer took it back, or the system distrusts it.
    Revoked,
    /// Nothing trusted vouches for it.
    Unknown,
    /// It is not one for signing documents (a website's certificate).
    NotForSigning,
}

/// What a certificate is asked to vouch for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Document,
    Time,
}

/// The certificates the system trusts (`platform::trust_store`).
pub trait TrustStore: Send + Sync {
    /// Whether `leaf` leads to a certificate the system trusts, through `others`, at `at`
    /// (seconds since the Unix epoch). Never goes online.
    fn judge(&self, leaf: &Certificate, others: &[Certificate], at: i64) -> Identity;
}

/// Judges `leaf`: by the user's list `own` first, then by the system.
pub fn judge(
    leaf: &Certificate,
    others: &[Certificate],
    at: i64,
    purpose: Purpose,
    own: &[Certificate],
    system: &dyn TrustStore,
) -> Identity {
    // One the user trusts by itself is trusted whatever it was made for.
    if own.iter().any(|c| c.der == leaf.der) {
        return if leaf.valid_at(at) {
            Identity::Trusted
        } else {
            Identity::Expired
        };
    }
    let fits = match purpose {
        Purpose::Document => leaf.may_sign_documents(),
        Purpose::Time => leaf.may_stamp_time(),
    };
    if !fits {
        return Identity::NotForSigning;
    }
    let by_user = follow(leaf, others, at, own);
    if by_user == Identity::Trusted {
        return by_user;
    }
    match (by_user, system.judge(leaf, others, at)) {
        (Identity::Expired, Identity::Unknown) => Identity::Expired,
        (_, by_system) => by_system,
    }
}

/// Follows issuers from `leaf` through `others` to one of `anchors`.
pub fn follow(
    leaf: &Certificate,
    others: &[Certificate],
    at: i64,
    anchors: &[Certificate],
) -> Identity {
    let mut steps = 200;
    let mut best = Identity::Unknown;
    walk(
        &mut vec![leaf],
        others,
        anchors,
        &mut steps,
        &mut |chain, anchor| {
            // (A trusted certificate's own dates count too.)
            let valid = chain.iter().all(|c| c.valid_at(at)) && anchor.valid_at(at);
            best = if valid {
                Identity::Trusted
            } else {
                Identity::Expired
            };
            valid
        },
    );
    best
}

/// Calls `found` with each chain that reaches an anchor, until it says to stop. `steps`
/// bounds the work a file with many certificates of one name can ask for.
fn walk<'a>(
    chain: &mut Vec<&'a Certificate>,
    others: &'a [Certificate],
    anchors: &'a [Certificate],
    steps: &mut u32,
    found: &mut dyn FnMut(&[&'a Certificate], &'a Certificate) -> bool,
) -> bool {
    let Some(&last) = chain.last() else {
        return false;
    };
    // The certificates between this one's issuer and the leaf.
    let between = chain.len() - 1;
    for anchor in anchors {
        if (anchor.der == last.der && chain.len() > 1 || last.issued_by(anchor, between))
            && found(chain, anchor)
        {
            return true;
        }
    }
    if chain.len() >= MAX_CHAIN {
        return false;
    }
    for next in others {
        if next.subject != last.issuer || chain.iter().any(|c| c.der == next.der) {
            continue;
        }
        if *steps == 0 {
            return false;
        }
        *steps -= 1;
        if last.issued_by(next, between) {
            chain.push(next);
            if walk(chain, others, anchors, steps, found) {
                return true;
            }
            chain.pop();
        }
    }
    false
}
