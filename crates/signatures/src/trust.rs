//! Whether a certificate leads to a root the system trusts.
//!
//! The roots are those of the PEM bundle the system keeps for TLS (Mozilla's list on most
//! systems; it holds the national CAs, such as the FNMT). On Windows there is no such file:
//! certificates are then «not checked», never «trusted». Revocation is not known: nothing is
//! asked over the network.
use crate::x509::{Certificate, KEY_CERT_SIGN};
use std::sync::OnceLock;

/// The deepest chain followed.
const MAX_CHAIN: usize = 8;

const BUNDLES: &[&str] = &[
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
    "/usr/local/share/certs/ca-root-nss.crt",
    "/usr/local/etc/ssl/cert.pem",
];

pub struct Store {
    pub roots: Vec<Certificate>,
    /// Where they were read from.
    pub source: String,
}

impl Store {
    pub fn from_pem(s: &str, source: &str) -> Store {
        Store { roots: Certificate::from_pem(s), source: source.into() }
    }
}

/// The store of the system, read once; `None` if there is none.
pub fn system() -> Option<&'static Store> {
    static S: OnceLock<Option<Store>> = OnceLock::new();
    S.get_or_init(|| {
        if !cfg!(unix) {
            return None;
        }
        for p in BUNDLES {
            if let Ok(s) = std::fs::read_to_string(p) {
                let st = Store::from_pem(&s, p);
                if !st.roots.is_empty() {
                    return Some(st);
                }
            }
        }
        None
    })
    .as_ref()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trust {
    /// It leads to this root of the system.
    Trusted { root: String },
    /// It does not: why.
    Untrusted(Reason),
    /// There are no roots to compare with.
    Unchecked,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    /// No root of the system issued the chain.
    UnknownRoot,
    /// A certificate of the chain was not valid at that time.
    Expired,
    /// An intermediate certificate may not issue others.
    NotCa,
    /// A critical extension this code does not know.
    UnknownExtension,
    /// The certificate may not sign documents (key usage or extended key usage).
    WrongUsage,
}

/// Follows the chain of `leaf` through `extra` (the certificates that came with the signature)
/// up to a root of `store`, checking every signature and validity at `at`.
pub fn check(leaf: &Certificate, extra: &[Certificate], store: Option<&Store>, at: i64) -> Trust {
    let Some(store) = store else { return Trust::Unchecked };
    if !leaf.signs_documents() {
        return Trust::Untrusted(Reason::WrongUsage);
    }
    let mut current = leaf;
    for depth in 0..MAX_CHAIN {
        if current.unknown_critical {
            return Trust::Untrusted(Reason::UnknownExtension);
        }
        if !current.valid_at(at) {
            return Trust::Untrusted(Reason::Expired);
        }
        if depth > 0 {
            // A CA: it may sign certificates, with this many CAs below it, and for documents.
            let below = depth as u64 - 1;
            if !current.ca || current.key_usage.is_some_and(|k| k & KEY_CERT_SIGN == 0) || current.path_len.is_some_and(|n| below > n) {
                return Trust::Untrusted(Reason::NotCa);
            }
            if !current.eku_allows_documents() {
                return Trust::Untrusted(Reason::WrongUsage);
            }
        }
        if current.name_constraints {
            return Trust::Untrusted(Reason::UnknownExtension);
        }
        // The root itself, or one issued by a root.
        if let Some(r) = store.roots.iter().find(|r| *r == current) {
            return Trust::Trusted { root: r.subject.display() };
        }
        let by_root = store.roots.iter().find(|r| r.subject.der == current.issuer.der && r.ca && r.valid_at(at) && r.path_len.is_none_or(|n| depth as u64 <= n) && current.signed_by(r));
        if let Some(r) = by_root {
            return Trust::Trusted { root: r.subject.display() };
        }
        let next = extra.iter().find(|c| *c != current && c.subject.der == current.issuer.der && current.signed_by(c));
        match next {
            Some(n) if !current.self_issued() => current = n,
            _ => return Trust::Untrusted(Reason::UnknownRoot),
        }
    }
    Trust::Untrusted(Reason::UnknownRoot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cert(n: &str) -> Certificate {
        Certificate::from_pem(&std::fs::read_to_string(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()).remove(0)
    }

    /// The certificates of `trust-cases.pem`, by common name.
    fn case(n: &str) -> Certificate {
        let all = Certificate::from_pem(&std::fs::read_to_string(format!("{}/tests/data/trust-cases.pem", env!("CARGO_MANIFEST_DIR"))).unwrap());
        all.into_iter().find(|c| c.subject.get("CN") == Some(n)).unwrap_or_else(|| panic!("{n}"))
    }

    #[test]
    fn usages_and_constraints_of_the_chain() {
        let store = Store { roots: vec![case("Trust Cases Root")], source: String::new() };
        let now = crate::date::now();
        let t = |leaf: &str, extra: &[&str]| check(&case(leaf), &extra.iter().map(|n| case(n)).collect::<Vec<_>>(), Some(&store), now);
        let trusted = Trust::Trusted { root: "Trust Cases Root".into() };
        // A TLS server certificate does not sign documents; one for mail does.
        assert_eq!(t("tls", &[]), Trust::Untrusted(Reason::WrongUsage));
        assert_eq!(t("mail", &[]), trusted);
        // Nor does what a CA for TLS servers issues.
        assert_eq!(t("under-tls", &["ca-tls"]), Trust::Untrusted(Reason::WrongUsage));
        // A CA whose key usage does not allow signing certificates.
        assert_eq!(t("under-nosign", &["ca-nosign"]), Trust::Untrusted(Reason::NotCa));
        // A CA below one with path length 0.
        assert_eq!(t("under-len", &["ca-len1", "ca-len0"]), Trust::Untrusted(Reason::NotCa));
        assert_eq!(t("ca-len1", &["ca-len0"]), Trust::Untrusted(Reason::WrongUsage), "a CA does not sign documents");
        // Name constraints are not checked here, so the chain is not trusted.
        assert_eq!(t("under-nc", &["ca-nc"]), Trust::Untrusted(Reason::UnknownExtension));
        assert!(case("weak").weak() && !case("mail").weak());
    }

    #[test]
    fn chains() {
        let (root, ca, user) = (cert("root.pem"), cert("ca.pem"), cert("user.pem"));
        let store = Store { roots: vec![root.clone()], source: String::new() };
        let now = crate::date::now();
        assert_eq!(check(&user, &[ca.clone()], Some(&store), now), Trust::Trusted { root: "RustyOffice Test Root".into() });
        assert_eq!(check(&user, &[], Some(&store), now), Trust::Untrusted(Reason::UnknownRoot));
        assert_eq!(check(&user, &[ca.clone()], None, now), Trust::Unchecked);
        let other = Store { roots: vec![cert("ec.pem")], source: String::new() };
        assert_eq!(check(&user, &[ca.clone(), root.clone()], Some(&other), now), Trust::Untrusted(Reason::UnknownRoot));
        assert_eq!(check(&cert("old.pem"), &[], Some(&store), now), Trust::Untrusted(Reason::Expired));
        // A CA certificate does not sign documents.
        assert_eq!(check(&ca, &[root.clone()], Some(&store), now), Trust::Untrusted(Reason::WrongUsage));
        // An intermediate the system trusts: the chain stops there.
        assert_eq!(check(&user, &[], Some(&Store { roots: vec![ca.clone()], source: String::new() }), now), Trust::Trusted { root: "RustyOffice Test Intermediate".into() });
    }
}
