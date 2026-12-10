//! Parser for the freedesktop `user-dirs.dirs` file.
//!
//! The file lives at `$XDG_CONFIG_HOME/user-dirs.dirs` and holds shell-style
//! assignments such as `XDG_DOWNLOAD_DIR="$HOME/Téléchargements"`. The folder
//! name is localized per user, so it cannot be guessed from the OS alone.
//! Pure functions only, so they are testable on every OS.

use std::path::{Path, PathBuf};

/// The Downloads folder named by the `XDG_DOWNLOAD_DIR` entry of
/// `user-dirs.dirs`, or `None` when the entry is missing, malformed,
/// relative, or disabled (the spec disables a folder by pointing it at
/// `$HOME`). The last assignment wins, as in a shell.
pub fn parse_download_dir(contents: &str, home: &Path) -> Option<PathBuf> {
    let mut found = None;
    for line in contents.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("XDG_DOWNLOAD_DIR") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        found = parse_value(value.trim(), home);
    }
    found.filter(|p| p.is_absolute() && p != home)
}

/// Unquotes a value and expands a leading `$HOME` / `${HOME}`.
fn parse_value(value: &str, home: &Path) -> Option<PathBuf> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '$' if out.is_empty() => {
                let mut rest: String = chars.by_ref().collect();
                rest = rest
                    .strip_prefix("{HOME}")
                    .or_else(|| rest.strip_prefix("HOME"))?
                    .to_owned();
                if !(rest.is_empty() || rest.starts_with('/')) {
                    return None;
                }
                return Some(PathBuf::from(format!("{}{rest}", home.to_str()?)));
            }
            // Any other expansion is not something the spec's files contain.
            '$' | '`' => return None,
            c => out.push(c),
        }
    }
    (!out.is_empty()).then(|| PathBuf::from(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/u";

    fn parse(contents: &str) -> Option<PathBuf> {
        parse_download_dir(contents, Path::new(HOME))
    }

    #[test]
    fn reads_the_default_entry() {
        let file =
            "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n";
        assert_eq!(parse(file), Some(PathBuf::from("/home/u/Downloads")));
    }

    #[test]
    fn reads_localized_names() {
        assert_eq!(
            parse("XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\""),
            Some(PathBuf::from("/home/u/Téléchargements"))
        );
        assert_eq!(
            parse("XDG_DOWNLOAD_DIR=\"${HOME}/Mes téléchargements\""),
            Some(PathBuf::from("/home/u/Mes téléchargements"))
        );
        assert_eq!(
            parse("XDG_DOWNLOAD_DIR = \"/data/dl\""),
            Some(PathBuf::from("/data/dl"))
        );
    }

    #[test]
    fn last_assignment_wins() {
        let file = "XDG_DOWNLOAD_DIR=\"$HOME/A\"\nXDG_DOWNLOAD_DIR=\"$HOME/B\"\n";
        assert_eq!(parse(file), Some(PathBuf::from("/home/u/B")));
    }

    #[test]
    fn rejects_unusable_values() {
        // Disabled by pointing at the home directory.
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"$HOME\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"$HOME/\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"relative/dir\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"$HOMEX/dir\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"$OTHER/dir\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"`id`\""), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=unquoted"), None);
        assert_eq!(parse("XDG_DOWNLOAD_DIR=\"\""), None);
        assert_eq!(parse("XDG_DOWNLOADS_DIR=\"$HOME/x\""), None);
        assert_eq!(parse(""), None);
    }
}
