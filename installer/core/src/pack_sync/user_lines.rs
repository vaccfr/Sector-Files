//! User settings stored as single `key:value` lines inside files the pack ships.
//!
//! These files must keep receiving pack updates, so they cannot be skipped
//! altogether. The shipped version is installed with the user's lines carried
//! over from the installed one.

use super::ownership::rel_path_str;
use super::plan::FileOp;
use std::path::Path;

/// Line prefixes (up to and including the `:` before the value) whose installed
/// value wins over the shipped one. `rel` is relative to the install root.
fn user_line_keys(rel: &Path) -> &'static [&'static str] {
    match rel_path_str(rel).as_str() {
        // Which monitor EuroScope opens on.
        "LFXX/Settings/Screen.txt" => &["m_ScreenNumber:"],
        // The user's own PDC key, encrypted by vSMR.
        "LFXX/Settings/Plugins.txt" => &["vSMR:pdc_key:"],
        rel if rel.to_ascii_lowercase().ends_with(".asr") => &["PLUGIN:vSMR:AvisoColorPalette:"],
        _ => &[],
    }
}

/// Turn the copies that would overwrite user lines into merging copies.
pub fn keep_user_lines(install_root: &Path, ops: &mut [FileOp]) {
    for op in ops {
        let FileOp::Copy { src, dst } = op else {
            continue;
        };
        let keys = dst.strip_prefix(install_root).map_or(&[][..], user_line_keys);
        if !keys.is_empty() {
            *op = FileOp::CopyKeepingLines {
                src: std::mem::take(src),
                dst: std::mem::take(dst),
                keys,
            };
        }
    }
}

/// `shipped`, with the line for each of `keys` taken from `installed` if it has
/// one. Works on bytes because EuroScope files are not guaranteed to be UTF-8.
pub fn merge(shipped: &[u8], installed: &[u8], keys: &[&str]) -> Vec<u8> {
    let eol: &[u8] = if shipped.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut lines: Vec<Vec<u8>> = shipped
        .split_inclusive(|b| *b == b'\n')
        .map(<[u8]>::to_vec)
        .collect();

    for key in keys {
        let Some(user_line) = installed
            .split(|b| *b == b'\n')
            .find(|line| line.starts_with(key.as_bytes()))
        else {
            continue;
        };
        let user_line = [user_line.trim_ascii_end(), eol].concat();

        if let Some(line) = lines.iter_mut().find(|l| l.starts_with(key.as_bytes())) {
            *line = user_line;
            continue;
        }
        // Not shipped: add it at the end, but inside the `END`-terminated block
        // that settings files use.
        let end = lines
            .iter()
            .rposition(|line| line.trim_ascii() == b"END")
            .unwrap_or(lines.len());
        if let Some(previous) = end.checked_sub(1).map(|i| &mut lines[i]) {
            if !previous.ends_with(b"\n") {
                previous.extend_from_slice(eol);
            }
        }
        lines.insert(end, user_line);
    }
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_line_does_not_join_an_unterminated_last_line() {
        assert_eq!(merge(b"a:1", b"k:user\n", &["k:"]), b"a:1\nk:user\n");
    }

    #[test]
    fn non_utf8_content_survives() {
        assert_eq!(
            merge(b"name:\xe9\r\nk:pack\r\n", b"k:user\r\n", &["k:"]),
            b"name:\xe9\r\nk:user\r\n"
        );
    }
}
