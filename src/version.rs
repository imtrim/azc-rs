use std::{fs::File, io::Read, path::Path};

use sha2::{Digest, Sha256};

pub const VERSION: &str = env!("AZC_VERSION");
pub const COMMIT: &str = env!("AZC_COMMIT");
pub const COMMIT_DATE: &str = env!("AZC_COMMIT_DATE");
pub const TARGET: &str = env!("AZC_TARGET");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer(pub u64, pub u64, pub u64);

impl SemVer {
    pub fn parse(s: &str) -> Option<Self> {
        let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let mut it = core.split('.').map(|p| p.parse::<u64>());
        let v = Self(it.next()?.ok()?, it.next()?.ok()?, it.next().unwrap_or(Ok(0)).ok()?);
        it.next().is_none().then_some(v)
    }
}

pub fn current() -> SemVer {
    SemVer::parse(VERSION).or_else(|| SemVer::parse(env!("CARGO_PKG_VERSION"))).unwrap_or(SemVer(0, 0, 0))
}

pub fn is_newer(tag: &str, than: SemVer) -> bool {
    SemVer::parse(tag).is_some_and(|v| v > than)
}

#[cfg(test)]
fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing() {
        assert_eq!(SemVer::parse("v1.2.3"), Some(SemVer(1, 2, 3)));
        assert_eq!(SemVer::parse("0.4"), Some(SemVer(0, 4, 0)));
        assert_eq!(SemVer::parse("v0.1.0-5-gabcdef0"), Some(SemVer(0, 1, 0)));
        assert_eq!(SemVer::parse("1.0.0+build"), Some(SemVer(1, 0, 0)));
        assert_eq!(SemVer::parse("abcdef0"), None);
        assert_eq!(SemVer::parse("1.2.3.4"), None);
        assert_eq!(SemVer::parse(""), None);
    }

    #[test]
    fn newer_detection() {
        assert!(is_newer("v0.2.0", SemVer(0, 1, 9)));
        assert!(is_newer("v1.0.0", SemVer(0, 9, 9)));
        assert!(!is_newer("v0.1.0", SemVer(0, 1, 0)));
        assert!(!is_newer("v0.0.9", SemVer(0, 1, 0)));
        assert!(!is_newer("nightly", SemVer(0, 1, 0)));
        assert!(current() >= SemVer(0, 0, 0));
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn hashing() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let path = std::env::temp_dir().join(format!("azc-hash-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(file_sha256(&path).unwrap(), sha256_hex(b"abc"));
        std::fs::remove_file(&path).ok();
        assert!(file_sha256(Path::new("/nonexistent/azc")).is_err());
    }
}
