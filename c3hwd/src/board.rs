// SPDX-License-Identifier: GPL-2.0-or-later
//! The board that c3hwd runs on, from the device tree. One image serves
//! several Crestron i.MX53 units.
//!
//! The compatible list of the device tree goes from the model to its
//! family, for example "crestron,dmps3-4k-150-c", "crestron,dmps3-4k-100-c",
//! "crestron,dmps3", "fsl,imx53". c3hwd uses the first entry that it
//! knows, so a model that it does not know gets the code of its family.
//! The DMPS3 family has the IN and OUT MCUs and the LM63 fan controller.
//! The CP3 family has the I/O processor.

use std::fs;

const COMPATIBLE: &str = "/proc/device-tree/compatible";

/// The entries of a compatible property (NUL-separated strings).
pub fn parse(raw: &[u8]) -> Vec<String> {
    raw.split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).to_string())
        .collect()
}

/// The compatible list of this board, most specific entry first.
pub fn compatibles() -> Vec<String> {
    fs::read(COMPATIBLE).map(|b| parse(&b)).unwrap_or_default()
}

pub fn model() -> String {
    fs::read_to_string("/proc/device-tree/model").unwrap_or_default().trim_end_matches('\0').to_string()
}

/// The Crestron entries without the vendor prefix, most specific first:
/// the profiles of the board (signal tables).
pub fn profiles_of(list: &[String]) -> Vec<String> {
    list.iter().filter_map(|c| c.strip_prefix("crestron,")).map(str::to_string).collect()
}

pub fn profiles() -> Vec<String> {
    profiles_of(&compatibles())
}

/// The board is in this family: an entry "crestron,<family>", or (for an
/// older device tree with only the model entry) a first entry that starts
/// with "crestron,<family>".
pub fn in_family(list: &[String], family: &str) -> bool {
    let entry = format!("crestron,{}", family);
    list.iter().any(|c| *c == entry) || list.first().is_some_and(|c| c.starts_with(&entry))
}

/// DMPS3 family: the MCUs and the LM63 must be there.
pub fn is_dmps3() -> bool {
    in_family(&compatibles(), "dmps3")
}

/// CP3 family: the I/O processor must be there.
pub fn is_cp3() -> bool {
    in_family(&compatibles(), "cp3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_nul_list() {
        assert_eq!(
            parse(b"crestron,dmps3-4k-100-c\0crestron,dmps3\0fsl,imx53\0"),
            list(&["crestron,dmps3-4k-100-c", "crestron,dmps3", "fsl,imx53"])
        );
    }

    #[test]
    fn unknown_model_gets_its_family() {
        let l = list(&["crestron,dmps3-4k-150-c", "crestron,dmps3-4k-100-c", "crestron,dmps3", "fsl,imx53"]);
        assert!(in_family(&l, "dmps3"));
        assert!(!in_family(&l, "cp3"));
        assert_eq!(profiles_of(&l), list(&["dmps3-4k-150-c", "dmps3-4k-100-c", "dmps3"]));
    }

    #[test]
    fn cp3n_is_cp3_family() {
        let l = list(&["crestron,cp3n", "crestron,cp3", "fsl,imx53"]);
        assert!(in_family(&l, "cp3"));
        assert!(!in_family(&l, "dmps3"));
    }

    #[test]
    fn old_device_tree_by_prefix() {
        assert!(in_family(&list(&["crestron,dmps3-4k-100-c", "fsl,imx53"]), "dmps3"));
        assert!(in_family(&list(&["crestron,cp3n", "fsl,imx53"]), "cp3"));
        assert!(!in_family(&list(&["fsl,imx53-qsb", "fsl,imx53"]), "dmps3"));
    }
}
