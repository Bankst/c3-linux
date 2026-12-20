// SPDX-License-Identifier: GPL-2.0-or-later
//! The input EDID block of the IN MCU (serial join 206 on input IDs 1-8,
//! and 9-10 on a DMPS3-4K-150-C).
//!
//! Layout (stock EdidData.CombineEdidDataAndMetadata, IMetadataBaseImpl):
//!   0   u16 LE total length = max(329, EDID length + 80)
//!   2   the EDID (128 or 256 bytes)
//!   +0  metadata version, must be 1
//!   +1  u64 LE error flags (the host sends 0, the MCU reports its result)
//!   +9  mismatched EDIDs: 0 ignore, 1 allow, 2 adapt (stock default 2)
//!   +10 16-byte GUID of the EDID file (zeros: no file)
//!   +26 display name, 50 bytes UTF-8 padded with spaces (zeros: no name)
//!   +76 extension byte 0
//!   last byte: checksum, so that the sum of all bytes is 0 mod 256.
//! The MCU applies a valid block and sends it back with the error flags set.

pub const META_LEN: usize = 78;
const MIN_TOTAL: usize = 329;

/// The error flag names (MCU result in the metadata, stock MetadataErrorFlags).
const ERRORS: &[(u64, &str)] = &[
    (0x1, "fatal error, EDID programmed"),
    (0x2, "does not fit the hardware, EDID programmed"),
    (0x4, "rejected, EDID not programmed"),
    (0x8, "modified, EDID programmed"),
    (0x100, "metadata version error"),
    (0x200, "metadata checksum error"),
    (0x400, "EDID data format error"),
    (0x800, "analog EDID on a digital-only input"),
    (0x1000, "digital EDID on an analog-only input"),
    (0x2000, "CEA EDID on a VESA-only input"),
    (0x4000, "CEA block missing on an HDMI input"),
    (0x10000, "deep colour not supported"),
    (0x20000, "high bit rate audio not supported"),
    (0x40000, "3D not supported"),
    (0x80000, "low bit rate audio not supported"),
    (0x100000, "unsupported audio format"),
    (0x200000, "audio support missing"),
    (0x400000, "exceeds the device bandwidth"),
];

/// Checks a raw EDID: header, length from the extension count, block checksums.
pub fn check(edid: &[u8]) -> Result<(), String> {
    if edid.len() < 128 || edid[..8] != [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00] {
        return Err("not an EDID (bad header)".into());
    }
    let n = 128 * (1 + edid[126] as usize);
    if edid.len() != n {
        return Err(format!("EDID length {} does not match its extension count ({} bytes)", edid.len(), n));
    }
    if n > 256 {
        return Err("only EDIDs of 1 or 2 blocks fit".into());
    }
    for (i, b) in edid.chunks(128).enumerate() {
        if b.iter().fold(0u8, |a, &x| a.wrapping_add(x)) != 0 {
            return Err(format!("EDID block {} has a bad checksum", i));
        }
    }
    Ok(())
}

/// The write block for an EDID.
pub fn block(edid: &[u8], name: &str, mismatch: u8) -> Result<Vec<u8>, String> {
    check(edid)?;
    if mismatch > 2 {
        return Err("mismatch must be 0, 1 or 2".into());
    }
    let total = MIN_TOTAL.max(edid.len() + META_LEN + 2);
    let mut a = vec![0u8; total];
    a[..2].copy_from_slice(&(total as u16).to_le_bytes());
    a[2..2 + edid.len()].copy_from_slice(edid);
    let m = 2 + edid.len();
    a[m] = 1;
    a[m + 9] = mismatch;
    let name = name.trim();
    if !name.is_empty() {
        let mut nb = format!("{:<50}", name).into_bytes();
        nb.truncate(50);
        a[m + 26..m + 26 + nb.len()].copy_from_slice(&nb);
    }
    let sum = a[..total - 1].iter().fold(0u8, |s, &x| s.wrapping_add(x));
    a[total - 1] = sum.wrapping_neg();
    Ok(a)
}

/// Decodes a block from the MCU: (EDID, version, error flags, name).
pub fn parse(b: &[u8]) -> Option<(Vec<u8>, u8, u64, String)> {
    if b.len() < 2 + 128 + META_LEN || b[2..10] != [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00] {
        return None;
    }
    let n = (128 * (1 + b[2 + 126] as usize)).min(256);
    let m = 2 + n;
    let meta = b.get(m..m + META_LEN)?;
    let err = u64::from_le_bytes(meta[1..9].try_into().ok()?);
    let name = String::from_utf8_lossy(&meta[26..76]).trim_matches(|c: char| c == ' ' || c == '\0').to_string();
    Some((b[2..m].to_vec(), meta[0], err, name))
}

/// The names of the set error flags.
pub fn errors(flags: u64) -> Vec<String> {
    let mut v: Vec<String> = ERRORS.iter().filter(|(b, _)| flags & b != 0).map(|(_, n)| n.to_string()).collect();
    let known: u64 = ERRORS.iter().map(|(b, _)| b).sum();
    if flags & !known != 0 {
        v.push(format!("other flags 0x{:x}", flags & !known));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid256() -> Vec<u8> {
        let mut e = vec![0u8; 256];
        e[..8].copy_from_slice(&[0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00]);
        e[126] = 1;
        for b in 0..2 {
            let s = e[b * 128..b * 128 + 127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
            e[b * 128 + 127] = s.wrapping_neg();
        }
        e
    }

    #[test]
    fn layout() {
        let b = block(&edid256(), "LG", 2).unwrap();
        assert_eq!(b.len(), 336);
        assert_eq!(&b[..2], &[0x50, 0x01]);
        assert_eq!(b[258], 1);
        assert_eq!(b[267], 2);
        assert_eq!(&b[284..287], b"LG ");
        assert_eq!(b.iter().fold(0u8, |a, &x| a.wrapping_add(x)), 0);
        let (e, v, err, name) = parse(&b).unwrap();
        assert_eq!((e.len(), v, err, name.as_str()), (256, 1, 0, "LG"));
        assert_eq!(errors(0x104), vec!["rejected, EDID not programmed", "metadata version error"]);
    }

    #[test]
    fn bad() {
        let mut e = edid256();
        e[20] ^= 1;
        assert!(block(&e, "", 2).is_err());
        assert!(block(&e[..128], "", 2).is_err());
    }
}
