// SPDX-License-Identifier: GPL-2.0-or-later
//! Install a bundle into the slot that is not running.
//!
//! 1. The running slot must be the good slot (a slot on try must be
//!    confirmed first, else the install overwrites the only good slot).
//! 2. A try of the target slot ends before the write starts.
//! 3. manifest and manifest.minisig come first in the bundle. The
//!    manifest must have the signature of a trusted key.
//! 4. Each file must be in the manifest, with its size and SHA-256. The
//!    root file system goes to the partition of the target slot, the other
//!    files to <slot>/ on the boot partition (new names first, renamed
//!    when all files are correct). The partition is read back.
//! 5. The state gets "try the target slot". U-Boot starts it at the next
//!    start, and c3-update confirm makes it the good slot.

use crate::manifest::{self, to_hex, Manifest};
use crate::state::{Slot, State};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

pub const KEYS: &str = "/etc/c3-update/keys";
pub const BOOT: &str = "/boot";
const MANIFEST_MAX: u64 = 64 * 1024;
const BLOCK: usize = 1 << 20;

/// A reader that hashes and counts what it reads.
struct Hashing<R> {
    inner: R,
    hash: Sha256,
    count: u64,
}

impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
}

pub fn trusted_keys(dir: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".pub") {
                if let Ok(t) = fs::read_to_string(e.path()) {
                    v.push((name, t));
                }
            }
        }
    }
    v.sort();
    v
}

fn mounted(dev: &str) -> bool {
    fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .any(|l| l.split_whitespace().next() == Some(dev))
}

fn partition_size(dev: &str) -> Result<u64, String> {
    let name = Path::new(dev).file_name().unwrap().to_string_lossy().to_string();
    let s = fs::read_to_string(format!("/sys/class/block/{}/size", name)).map_err(|e| format!("{}: {}", dev, e))?;
    Ok(s.trim().parse::<u64>().map_err(|e| e.to_string())? * 512)
}

fn read_small<R: Read>(r: R, what: &str) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    r.take(MANIFEST_MAX + 1).read_to_end(&mut v).map_err(|e| format!("{}: {}", what, e))?;
    if v.len() as u64 > MANIFEST_MAX {
        return Err(format!("{}: too large", what));
    }
    Ok(v)
}

/// Decompresses the root file system into the partition. Returns the
/// SHA-256 and the size of the compressed data, and the SHA-256 and the
/// size of the raw data.
fn write_rootfs<R: Read>(src: R, dev: &str, max: u64) -> Result<([u8; 32], u64, [u8; 32], u64), String> {
    let mut packed = Hashing { inner: src, hash: Sha256::new(), count: 0 };
    let mut raw_hash = Sha256::new();
    let mut raw_count = 0u64;
    {
        let mut dec = ruzstd::decoding::StreamingDecoder::new(&mut packed).map_err(|e| format!("rootfs: {}", e))?;
        let mut out = OpenOptions::new().write(true).open(dev).map_err(|e| format!("{}: {}", dev, e))?;
        let mut buf = vec![0u8; BLOCK];
        loop {
            let n = read_full(&mut dec, &mut buf).map_err(|e| format!("rootfs: {}", e))?;
            if n == 0 {
                break;
            }
            raw_count += n as u64;
            if raw_count > max {
                return Err(format!("rootfs: larger than {} ({} bytes)", dev, max));
            }
            raw_hash.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| format!("{}: {}", dev, e))?;
        }
        out.sync_all().map_err(|e| format!("{}: {}", dev, e))?;
    }
    // The rest of the zstd stream (a checksum) and the end of the tar entry
    io::copy(&mut packed, &mut io::sink()).map_err(|e| e.to_string())?;
    Ok((packed.hash.finalize().into(), packed.count, raw_hash.finalize().into(), raw_count))
}

fn read_full<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Reads the first `len` bytes of the partition from the card (not from
/// the page cache) and returns their SHA-256.
fn read_back(dev: &str, len: u64) -> Result<[u8; 32], String> {
    let mut f = OpenOptions::new().read(true).custom_flags(libc::O_DIRECT).open(dev).map_err(|e| format!("{}: {}", dev, e))?;
    let mut buf = crate::Aligned::new(BLOCK);
    let mut h = Sha256::new();
    let mut left = len;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    while left > 0 {
        let n = read_full(&mut f, buf.as_mut()).map_err(|e| format!("{}: {}", dev, e))?;
        if n == 0 {
            return Err(format!("{}: short read", dev));
        }
        let take = (n as u64).min(left) as usize;
        h.update(&buf.as_ref()[..take]);
        left -= take as u64;
    }
    Ok(h.finalize().into())
}

/// Writes one boot file to <dir>/.<name>.new. Returns its SHA-256 and size.
/// The largest boot file (a kernel or a DTB) that c3-update keeps in memory.
const BOOT_FILE_MAX: u64 = 32 << 20;

/// Reads a boot file of the bundle into memory, with its SHA-256.
fn read_boot_file<R: Read>(src: R, name: &str) -> Result<(Vec<u8>, [u8; 32]), String> {
    let mut v = Vec::new();
    src.take(BOOT_FILE_MAX + 1).read_to_end(&mut v).map_err(|e| format!("{}: {}", name, e))?;
    if v.len() as u64 > BOOT_FILE_MAX {
        return Err(format!("{}: larger than {} bytes", name, BOOT_FILE_MAX));
    }
    let h: [u8; 32] = Sha256::digest(&v).into();
    Ok((v, h))
}

fn write_boot_file(dir: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let tmp = dir.join(format!(".{}.new", name));
    let mut out = File::create(&tmp).map_err(|e| format!("{}: {}", tmp.display(), e))?;
    out.write_all(data).map_err(|e| format!("{}: {}", tmp.display(), e))?;
    out.sync_all().map_err(|e| e.to_string())
}

/// /boot (FAT, no journal, the boot files of both slots) is mounted
/// read-only, so that a power cut cannot damage it. This guard mounts it
/// read-write for a short write and read-only again at the end (after a
/// sync). If it was read-write before (a user edits c3.txt), it stays so.
struct BootRw {
    was_ro: bool,
}

fn boot_is_ro() -> bool {
    ro_in(&fs::read_to_string("/proc/mounts").unwrap_or_default(), BOOT)
}

/// The mount point is mounted read-only in this /proc/mounts text.
fn ro_in(mounts: &str, point: &str) -> bool {
    mounts.lines().any(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        f.len() > 3 && f[1] == point && f[3].split(',').any(|o| o == "ro")
    })
}

fn remount_boot(mode: &str) -> Result<(), String> {
    let st = std::process::Command::new("mount")
        .args(["-o", &format!("remount,{}", mode), BOOT])
        .status()
        .map_err(|e| format!("mount: {}", e))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("cannot mount {} {}", BOOT, mode))
    }
}

impl BootRw {
    fn new() -> Result<BootRw, String> {
        let was_ro = boot_is_ro();
        if was_ro {
            remount_boot("rw")?;
        }
        Ok(BootRw { was_ro })
    }
}

impl Drop for BootRw {
    fn drop(&mut self) {
        if self.was_ro {
            unsafe { libc::sync() };
            if let Err(e) = remount_boot("ro") {
                eprintln!("c3-update: {}", e);
            }
        }
    }
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        unsafe { libc::fsync(d.as_raw_fd()) };
    }
}

/// Removes the boot files of a slot, so that it cannot start.
fn clear_boot_dir(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
    sync_dir(dir);
}

/// Checks a bundle without a write: the signature, then the size and the
/// SHA-256 of each file and of the raw root file system.
pub fn verify<R: Read>(bundle: R, keys_dir: &str) -> Result<String, String> {
    let mut ar = tar::Archive::new(bundle);
    let mut entries = ar.entries().map_err(|e| format!("bundle: {}", e))?;
    let mut next = |want: &str| -> Result<Vec<u8>, String> {
        let e = entries.next().ok_or_else(|| format!("bundle: no {}", want))?.map_err(|e| format!("bundle: {}", e))?;
        let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
        if name != want {
            return Err(format!("bundle: {} first, not {}", want, name));
        }
        read_small(e, want)
    };
    let mtext = next("manifest")?;
    let sig = next("manifest.minisig")?;
    let key = manifest::verify(&mtext, &String::from_utf8_lossy(&sig), &trusted_keys(keys_dir))?;
    let m = Manifest::parse(&String::from_utf8_lossy(&mtext))?;
    let mut seen = Vec::new();
    for e in entries {
        let e = e.map_err(|e| format!("bundle: {}", e))?;
        let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
        let want = m.files.get(&name).ok_or_else(|| format!("bundle: {} is not in the manifest", name))?;
        if seen.contains(&name) {
            return Err(format!("bundle: {} two times", name));
        }
        let mut src = Hashing { inner: e, hash: Sha256::new(), count: 0 };
        if name == m.rootfs {
            let (raw_count, raw_hash) = {
                let dec = ruzstd::decoding::StreamingDecoder::new(&mut src).map_err(|e| format!("rootfs: {}", e))?;
                let mut raw = Hashing { inner: dec, hash: Sha256::new(), count: 0 };
                io::copy(&mut raw, &mut io::sink()).map_err(|e| format!("rootfs: {}", e))?;
                (raw.count, <[u8; 32]>::from(raw.hash.finalize()))
            };
            if raw_count != m.raw_size || raw_hash != m.raw_sha256 {
                return Err(format!("{}: the raw data is not the manifest value", name));
            }
        }
        io::copy(&mut src, &mut io::sink()).map_err(|e| e.to_string())?;
        if src.count != want.size || <[u8; 32]>::from(src.hash.finalize()) != want.sha256 {
            return Err(format!("{}: SHA-256 or size is not the manifest value", name));
        }
        seen.push(name);
    }
    for name in m.files.keys() {
        if !seen.contains(name) {
            return Err(format!("bundle: no {}", name));
        }
    }
    Ok(format!("{}: {} files, signed by {}", m.version, seen.len(), key))
}

pub fn install<R: Read>(bundle: R, running: Slot) -> Result<(Slot, String), String> {
    let mut st = State::read()?;
    if st.good != running {
        return Err(format!(
            "slot {} runs, but the good slot is {} ({}). Confirm the running slot first (c3-update mark-good).",
            running.name(),
            st.good.name(),
            st
        ));
    }
    let target = running.other();
    let dev = target.partition();
    if mounted(dev) {
        return Err(format!("{} (slot {}) is mounted", dev, target.name()));
    }
    let max = partition_size(dev)?;
    if st.try_slot == Some(target) {
        st.try_slot = None;
        st.tries = 0;
        st.write()?;
        eprintln!("c3-update: the try of slot {} ends", target.name());
    }

    let mut ar = tar::Archive::new(bundle);
    let mut entries = ar.entries().map_err(|e| format!("bundle: {}", e))?;
    let mut next = |want: &str| -> Result<Vec<u8>, String> {
        let e = entries.next().ok_or_else(|| format!("bundle: no {}", want))?.map_err(|e| format!("bundle: {}", e))?;
        let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
        if name != want {
            return Err(format!("bundle: {} first, not {}", want, name));
        }
        read_small(e, want)
    };
    let mtext = next("manifest")?;
    let sig = next("manifest.minisig")?;
    let key = manifest::verify(&mtext, &String::from_utf8_lossy(&sig), &trusted_keys(KEYS))?;
    let m = Manifest::parse(&String::from_utf8_lossy(&mtext))?;
    eprintln!("c3-update: bundle {} signed by {}, to slot {}", m.version, key, target.name());
    if m.raw_size > max {
        return Err(format!("rootfs: {} bytes, {} has {}", m.raw_size, dev, max));
    }

    let boot_dir = PathBuf::from(BOOT).join(target.name());
    // The slot cannot start while its root file system is written: its boot
    // files go first (one short read-write time of /boot).
    {
        let _rw = BootRw::new()?;
        clear_boot_dir(&boot_dir);
        fs::create_dir_all(&boot_dir).map_err(|e| format!("{}: {}", boot_dir.display(), e))?;
    }
    let result = (|| -> Result<(), String> {
        let mut seen = Vec::new();
        // The boot files wait in memory until the root file system is
        // written and read back. Then they go to /boot in one short write.
        let mut boot_files: Vec<(String, Vec<u8>)> = Vec::new();
        for e in entries {
            let e = e.map_err(|e| format!("bundle: {}", e))?;
            let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
            let want = m.files.get(&name).ok_or_else(|| format!("bundle: {} is not in the manifest", name))?;
            if seen.contains(&name) {
                return Err(format!("bundle: {} two times", name));
            }
            if name == m.rootfs {
                eprintln!("c3-update: {} -> {} ({} bytes)", name, dev, m.raw_size);
                let (h, n, raw_h, raw_n) = write_rootfs(e, dev, max)?;
                if n != want.size || h != want.sha256 {
                    return Err(format!("{}: SHA-256 {} ({} bytes) is not the manifest value", name, to_hex(&h), n));
                }
                if raw_n != m.raw_size || raw_h != m.raw_sha256 {
                    return Err(format!("{}: the raw data has SHA-256 {} ({} bytes), not the manifest value", name, to_hex(&raw_h), raw_n));
                }
                eprintln!("c3-update: read back {}", dev);
                let back = read_back(dev, m.raw_size)?;
                if back != m.raw_sha256 {
                    return Err(format!("{}: the read-back SHA-256 is {}, not the manifest value", dev, to_hex(&back)));
                }
            } else {
                let (data, h) = read_boot_file(e, &name)?;
                let n = data.len() as u64;
                if n != want.size || h != want.sha256 {
                    return Err(format!("{}: SHA-256 {} ({} bytes) is not the manifest value", name, to_hex(&h), n));
                }
                boot_files.push((name.clone(), data));
            }
            seen.push(name);
        }
        for name in m.files.keys() {
            if !seen.contains(name) {
                return Err(format!("bundle: no {}", name));
            }
        }
        let _rw = BootRw::new()?;
        for (name, data) in &boot_files {
            write_boot_file(&boot_dir, name, data)?;
        }
        for (name, _) in &boot_files {
            fs::rename(boot_dir.join(format!(".{}.new", name)), boot_dir.join(name)).map_err(|e| e.to_string())?;
        }
        fs::write(boot_dir.join("version"), format!("{}\n", m.version)).map_err(|e| e.to_string())?;
        sync_dir(&boot_dir);
        Ok(())
    })();
    if let Err(e) = result {
        if let Ok(_rw) = BootRw::new() {
            clear_boot_dir(&boot_dir);
        }
        return Err(format!("{} (slot {} has no system now)", e, target.name()));
    }

    st.try_slot = Some(target);
    st.tries = 0;
    st.write()?;
    Ok((target, m.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_mount_state() {
        let m = "/dev/root / ext4 ro,noatime 0 0\n/dev/mmcblk0p1 /boot vfat ro,noatime,fmask=0022 0 0\n";
        assert!(ro_in(m, "/boot"));
        assert!(!ro_in("/dev/mmcblk0p1 /boot vfat rw,noatime,errors=remount-ro 0 0\n", "/boot"));
        assert!(!ro_in("/dev/mmcblk0p1 /bootx vfat ro 0 0\n", "/boot"));
    }
}
