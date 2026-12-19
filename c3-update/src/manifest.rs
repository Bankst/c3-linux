// SPDX-License-Identifier: GPL-2.0-or-later
//! The manifest of an update bundle. The bundle is a tar file:
//!
//!   manifest           this text, signed
//!   manifest.minisig   the minisign signature of manifest
//!   <files>            in any order, each listed in manifest
//!
//! manifest:
//!
//!   c3-update-bundle 1
//!   version c3-linux-20261219
//!   file <name> <size> <sha256>                one line for each file
//!   rootfs <name> <raw size> <raw sha256>      the file with the root
//!                                              file system (zstd)
//!
//! The other files (the kernel, the DTBs) go to <slot>/ on the boot
//! partition.

use minisign_verify::{PublicKey, Signature};
use std::collections::BTreeMap;

pub const HEADER: &str = "c3-update-bundle 1";

#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    pub size: u64,
    pub sha256: [u8; 32],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub files: BTreeMap<String, FileEntry>,
    pub rootfs: String,
    pub raw_size: u64,
    pub raw_sha256: [u8; 32],
}

pub fn hex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// A file name of the bundle: no folder, no hidden file.
pub fn safe_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 100
        && !n.starts_with('.')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(format!("manifest: the first line is not \"{}\"", HEADER));
        }
        let mut version = None;
        let mut files = BTreeMap::new();
        let mut rootfs = None;
        for (n, line) in lines.enumerate() {
            let f: Vec<&str> = line.split_whitespace().collect();
            let bad = || format!("manifest line {}: {:?}", n + 2, line);
            match f.as_slice() {
                [] => {}
                ["version", v] => version = Some(v.to_string()),
                ["file", name, size, sha] => {
                    if !safe_name(name) {
                        return Err(bad());
                    }
                    let e = FileEntry { size: size.parse().map_err(|_| bad())?, sha256: hex32(sha).ok_or_else(bad)? };
                    if files.insert(name.to_string(), e).is_some() {
                        return Err(format!("manifest: {} two times", name));
                    }
                }
                ["rootfs", name, size, sha] => {
                    rootfs = Some((name.to_string(), size.parse::<u64>().map_err(|_| bad())?, hex32(sha).ok_or_else(bad)?));
                }
                _ => return Err(bad()),
            }
        }
        let version = version.ok_or("manifest: no version")?;
        let (rootfs, raw_size, raw_sha256) = rootfs.ok_or("manifest: no rootfs")?;
        if !files.contains_key(&rootfs) {
            return Err(format!("manifest: the rootfs file {} is not a file of the bundle", rootfs));
        }
        if !files.contains_key("zImage") {
            return Err("manifest: no zImage".into());
        }
        Ok(Manifest { version, files, rootfs, raw_size, raw_sha256 })
    }
}

/// The key of a minisign public key file: the line after the comment.
pub fn public_key(text: &str) -> Result<PublicKey, String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("untrusted comment:"))
        .ok_or("no key in the file")?;
    PublicKey::from_base64(line).map_err(|e| e.to_string())
}

/// Verifies the manifest with the trusted keys. Returns the name of the key
/// that signed it.
pub fn verify(manifest: &[u8], signature: &str, keys: &[(String, String)]) -> Result<String, String> {
    let sig = Signature::decode(signature).map_err(|e| format!("manifest.minisig: {}", e))?;
    if keys.is_empty() {
        return Err("no trusted keys (/etc/c3-update/keys/*.pub)".into());
    }
    for (name, text) in keys {
        let Ok(pk) = public_key(text) else { continue };
        if pk.verify(manifest, &sig, false).is_ok() {
            return Ok(name.clone());
        }
    }
    Err("the signature of the bundle does not match a trusted key".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn text() -> String {
        format!(
            "c3-update-bundle 1\nversion c3-linux-20261219\nfile rootfs.ext4.zst 100 {s}\nfile zImage 200 {s}\n\
             file imx53-crestron-cp3n.dtb 300 {s}\nrootfs rootfs.ext4.zst 1073741824 {s}\n",
            s = SHA
        )
    }

    #[test]
    fn parse_good() {
        let m = Manifest::parse(&text()).unwrap();
        assert_eq!(m.version, "c3-linux-20261219");
        assert_eq!(m.files.len(), 3);
        assert_eq!(m.rootfs, "rootfs.ext4.zst");
        assert_eq!(m.raw_size, 1 << 30);
        assert_eq!(to_hex(&m.raw_sha256), SHA);
    }

    #[test]
    fn parse_bad() {
        assert!(Manifest::parse("c3-update-bundle 2\n").is_err());
        assert!(Manifest::parse(&text().replace("zImage", "../zImage")).is_err());
        assert!(Manifest::parse(&text().replace("version c3-linux-20261219\n", "")).is_err());
        assert!(Manifest::parse(&text().replace("rootfs rootfs.ext4.zst", "rootfs other.zst")).is_err());
        assert!(Manifest::parse(&(text() + &format!("file zImage 1 {}\n", SHA))).is_err());
        assert!(Manifest::parse(&text().replace(&SHA[..2], "zz")).is_err());
    }

    #[test]
    fn names() {
        assert!(safe_name("imx53-crestron-dmps3-4k-100-c.dtb"));
        assert!(!safe_name("a/b"));
        assert!(!safe_name(".hidden"));
        assert!(!safe_name(""));
    }

    // A test key pair (the secret key is not kept) and a signature of
    // testdata/manifest, made with minisign 0.12.
    #[test]
    fn signature() {
        let m = include_bytes!("testdata/manifest");
        let sig = include_str!("testdata/manifest.minisig");
        let keys = vec![("test.pub".to_string(), include_str!("testdata/test.pub").to_string())];
        assert_eq!(verify(m, sig, &keys).unwrap(), "test.pub");
        let mut changed = m.to_vec();
        changed[20] ^= 1;
        assert!(verify(&changed, sig, &keys).is_err());
        assert!(verify(m, sig, &[]).is_err());
    }
}
