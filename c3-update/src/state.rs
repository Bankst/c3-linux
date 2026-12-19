// SPDX-License-Identifier: GPL-2.0-or-later
//! The A/B slot state: one text sector at card LBA 0x800, in the format of
//! U-Boot "env import -t" (dmps3.env, c3_ab_select). U-Boot reads it at
//! each start, counts the starts of a try slot and writes it back.
//!
//!   c3_ab=1      the sector holds a state (U-Boot checks the first bytes)
//!   c3_slot=a    the good slot
//!   c3_try=b     the slot to try (not there: no try)
//!   c3_tries=1   the starts of c3_try so far (hex)

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;

pub const DISK: &str = "/dev/mmcblk0";
pub const OFFSET: u64 = 0x800 * 512;
pub const SECTOR: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub fn parse(s: &str) -> Option<Slot> {
        match s.trim() {
            "a" => Some(Slot::A),
            "b" => Some(Slot::B),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slot::A => "a",
            Slot::B => "b",
        }
    }

    pub fn other(self) -> Slot {
        match self {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        }
    }

    /// The root file system partition of the slot.
    pub fn partition(self) -> &'static str {
        match self {
            Slot::A => "/dev/mmcblk0p2",
            Slot::B => "/dev/mmcblk0p3",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub good: Slot,
    pub try_slot: Option<Slot>,
    pub tries: u32,
}

impl Default for State {
    fn default() -> State {
        State { good: Slot::A, try_slot: None, tries: 0 }
    }
}

impl State {
    /// The state in a sector. A sector without "c3_a" at the start (a new
    /// card) is the default state, as in U-Boot.
    pub fn parse(sector: &[u8]) -> State {
        let mut st = State::default();
        if !sector.starts_with(b"c3_a") {
            return st;
        }
        let end = sector.iter().position(|&b| b == 0).unwrap_or(sector.len());
        let text = String::from_utf8_lossy(&sector[..end]);
        let mut ab = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k {
                "c3_ab" => ab = v == "1",
                "c3_slot" => st.good = Slot::parse(v).unwrap_or(Slot::A),
                "c3_try" => st.try_slot = Slot::parse(v),
                "c3_tries" => st.tries = u32::from_str_radix(v.trim(), 16).unwrap_or(0),
                _ => {}
            }
        }
        if !ab || st.try_slot == Some(st.good) {
            st.try_slot = None;
        }
        if st.try_slot.is_none() {
            st.tries = 0;
        }
        st
    }

    /// The sector: the text, then NUL bytes.
    pub fn sector(&self) -> [u8; SECTOR] {
        let mut text = format!("c3_ab=1\nc3_slot={}\n", self.good.name());
        if let Some(t) = self.try_slot {
            text += &format!("c3_try={}\nc3_tries={:x}\n", t.name(), self.tries);
        }
        let mut s = [0u8; SECTOR];
        s[..text.len()].copy_from_slice(text.as_bytes());
        s
    }

    pub fn read() -> Result<State, String> {
        let mut f = OpenOptions::new().read(true).custom_flags(libc::O_DIRECT).open(DISK).map_err(|e| format!("{}: {}", DISK, e))?;
        let mut buf = crate::Aligned::new(4096);
        f.seek(SeekFrom::Start(OFFSET)).map_err(|e| e.to_string())?;
        f.read_exact(buf.as_mut()).map_err(|e| format!("{}: read the slot state: {}", DISK, e))?;
        Ok(State::parse(&buf.as_ref()[..SECTOR]))
    }

    /// Writes the sector (O_DIRECT, then fsync) and reads it back.
    pub fn write(&self) -> Result<(), String> {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_DIRECT)
            .open(DISK)
            .map_err(|e| format!("{}: {}", DISK, e))?;
        let mut buf = crate::Aligned::new(SECTOR);
        buf.as_mut().copy_from_slice(&self.sector());
        f.seek(SeekFrom::Start(OFFSET)).map_err(|e| e.to_string())?;
        f.write_all(buf.as_ref()).map_err(|e| format!("{}: write the slot state: {}", DISK, e))?;
        f.sync_all().map_err(|e| e.to_string())?;
        let back = State::read()?;
        if back != *self {
            return Err(format!("the slot state reads back as {:?}, not {:?}", back, self));
        }
        Ok(())
    }
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "good slot {}", self.good.name())?;
        if let Some(t) = self.try_slot {
            write!(f, ", try slot {} ({} of 3 starts)", t.name(), self.tries)?;
        }
        Ok(())
    }
}

/// The slot of this start, from the kernel command line (c3.slot=).
pub fn running_slot(cmdline: &str) -> Option<Slot> {
    cmdline.split_whitespace().find_map(|w| w.strip_prefix("c3.slot=")).and_then(Slot::parse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_card_is_slot_a() {
        assert_eq!(State::parse(&[0u8; SECTOR]), State::default());
        assert_eq!(State::parse(&[b'x'; SECTOR]), State::default());
    }

    #[test]
    fn uboot_sector() {
        // As U-Boot writes it (env export -t): any order, NUL at the end
        let mut s = [0u8; SECTOR];
        let t = b"c3_ab=1\nc3_slot=a\nc3_tries=2\nc3_try=b\n";
        s[..t.len()].copy_from_slice(t);
        assert_eq!(State::parse(&s), State { good: Slot::A, try_slot: Some(Slot::B), tries: 2 });
    }

    #[test]
    fn round_trip() {
        for st in [
            State::default(),
            State { good: Slot::B, try_slot: None, tries: 0 },
            State { good: Slot::A, try_slot: Some(Slot::B), tries: 0 },
            State { good: Slot::B, try_slot: Some(Slot::A), tries: 0x1a },
        ] {
            let s = st.sector();
            assert!(s.starts_with(b"c3_ab=1\n"));
            assert_eq!(State::parse(&s), st);
        }
    }

    #[test]
    fn try_of_the_good_slot_is_no_try() {
        let mut s = [0u8; SECTOR];
        let t = b"c3_ab=1\nc3_slot=b\nc3_try=b\nc3_tries=1\n";
        s[..t.len()].copy_from_slice(t);
        assert_eq!(State::parse(&s), State { good: Slot::B, try_slot: None, tries: 0 });
    }

    #[test]
    fn slot_from_cmdline() {
        assert_eq!(running_slot("console=ttymxc0,115200 c3.slot=b root=/dev/mmcblk0p3"), Some(Slot::B));
        assert_eq!(running_slot("console=ttymxc0,115200 root=/dev/mmcblk0p2"), None);
    }
}
