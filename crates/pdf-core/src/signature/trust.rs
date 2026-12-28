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

    /// The issuers from `leaf`'s to the one the system trusts, for a trusted `leaf`; empty
    /// if the system can't say, and then nothing is asked about them.
    fn path(&self, _leaf: &Certificate, _others: &[Certificate], _at: i64) -> Vec<Certificate> {
        Vec::new()
    }
}

/// Who a certificate names, as far as it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub identity: Identity,
    /// Of a trusted one: its issuers, one after another, to the one trusted. Empty for one
    /// the user trusts by itself.
    pub path: Vec<Certificate>,
}

impl From<Identity> for Judged {
    fn from(identity: Identity) -> Judged {
        Judged {
            identity,
            path: Vec::new(),
        }
    }
}

/// Judges `leaf`: by the user's list `own` first, then by the system.
pub fn judge(
    leaf: &Certificate,
    others: &[Certificate],
    at: i64,
    purpose: Purpose,
    own: &[Certificate],
    system: &dyn TrustStore,
) -> Judged {
    // One the user trusts by itself is trusted whatever it was made for.
    if own.iter().any(|c| c.der == leaf.der) {
        return if leaf.valid_at(at) {
            Identity::Trusted
        } else {
            Identity::Expired
        }
        .into();
    }
    let fits = match purpose {
        Purpose::Document => leaf.may_sign_documents(),
        Purpose::Time => leaf.may_stamp_time(),
    };
    if !fits {
        return Identity::NotForSigning.into();
    }
    let by_user = reach(leaf, others, at, own);
    if by_user.identity == Identity::Trusted {
        return by_user;
    }
    match (by_user.identity, system.judge(leaf, others, at)) {
        (Identity::Expired, Identity::Unknown) => Identity::Expired.into(),
        (_, Identity::Trusted) => Judged {
            identity: Identity::Trusted,
            path: system.path(leaf, others, at),
        },
        (_, by_system) => by_system.into(),
    }
}

/// Follows issuers from `leaf` through `others` to one of `anchors`.
pub fn reach(
    leaf: &Certificate,
    others: &[Certificate],
    at: i64,
    anchors: &[Certificate],
) -> Judged {
    let mut steps = 200;
    let mut best = Judged::from(Identity::Unknown);
    walk(
        &mut vec![leaf],
        others,
        anchors,
        &mut steps,
        &mut |chain, anchor| {
            // (A trusted certificate's own dates count too.)
            let valid = chain.iter().all(|c| c.valid_at(at)) && anchor.valid_at(at);
            best = if valid {
                let mut path: Vec<_> = chain[1..].iter().map(|&c| c.clone()).collect();
                if path.last() != Some(anchor) {
                    path.push(anchor.clone());
                }
                Judged {
                    identity: Identity::Trusted,
                    path,
                }
            } else {
                Identity::Expired.into()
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
