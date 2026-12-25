//! Language, numbers and search words: what the window and the terminal have in common.

use std::io::{Error, ErrorKind};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static GERMAN: AtomicBool = AtomicBool::new(true);

pub fn set_german(on: bool) {
    // the tests run side by side and all expect German
    GERMAN.store(on || cfg!(test), Relaxed);
}

#[cfg(test)]
thread_local! {
    /// for a test that looks at both languages
    pub static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn german() -> bool {
    #[cfg(test)]
    if ENGLISH.get() {
        return false;
    }
    GERMAN.load(Relaxed)
}

pub fn t<'a>(de: &'a str, en: &'a str) -> &'a str {
    if german() { de } else { en }
}

/// What went wrong with a file or folder. What is not among the usual reasons, the system says itself.
pub fn reason(e: &Error) -> String {
    #[cfg(windows)]
    match e.raw_os_error() {
        // in use, as a whole or in part
        Some(32 | 33) => return t("Ein anderes Programm benutzt es gerade.", "Another program is using it.").into(),
        // the kind of these is `NotFound`, or none at all
        Some(53 | 64 | 67) => {
            return t("Das Netzlaufwerk ist nicht erreichbar.", "The network drive cannot be reached.").into();
        }
        _ => {}
    }
    match e.kind() {
        ErrorKind::NotFound => t("Das gibt es nicht (mehr).", "It does not exist (any more)."),
        ErrorKind::PermissionDenied => t("Der Zugriff ist gesperrt.", "Access is denied."),
        ErrorKind::NotADirectory => t("Das ist kein Ordner.", "This is not a folder."),
        _ => return e.to_string(),
    }
    .into()
}

/// 1234567 → 1.234.567
pub fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(t(".", ","));
        }
        out.push(c);
    }
    out
}

pub fn decimal(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if german() { s.replace('.', ",") } else { s }
}

/// 0.571 → 57,1 %
pub fn percent(part: f64) -> String {
    format!("{} %", decimal(part * 100.0, 1))
}

pub fn bytes(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        // 1023,96 would be shown as 1024,0
        if v < 1023.95 {
            return if unit == "B" { format!("{n} B") } else { format!("{} {unit}", decimal(v, 1)) };
        }
        v /= 1024.0;
    }
    format!("{} TB", decimal(v, 1))
}

/// "1 Datei", "3.000 Dateien"
pub fn files(n: u64) -> String {
    format!("{} {}", count(n), if n == 1 { t("Datei", "file") } else { t("Dateien", "files") })
}

pub fn date(seconds: u32) -> String {
    if seconds == 0 {
        return String::new();
    }
    let (y, m, d) = crate::sys::local_date(seconds);
    if german() { format!("{d:02}.{m:02}.{y}") } else { format!("{y}-{m:02}-{d:02}") }
}

pub fn freed_note(n: u64, freed: u64, for_good: bool) -> String {
    let what = if for_good {
        t("gelöscht", "deleted")
    } else {
        t(
            "im Papierkorb. Der Platz wird frei, sobald er geleert ist",
            "in the recycle bin. The space is free once you empty it",
        )
    };
    let many = if n == 1 { String::new() } else { format!(" ({})", count(n)) };
    format!("{}{many} {what}.", bytes(freed))
}

/// Words that must all be in the name, or a pattern with `*` and `?` for the whole name.
pub struct Query {
    words: Vec<String>,
}

impl Query {
    pub fn new(q: &str) -> Query {
        Query { words: q.to_lowercase().split_whitespace().map(str::to_string).collect() }
    }

    pub fn fits(&self, name: &[u8]) -> bool {
        if self.words.is_empty() {
            return true;
        }
        let name = if name.is_ascii() {
            name.to_ascii_lowercase()
        } else {
            String::from_utf8_lossy(name).to_lowercase().into_bytes()
        };
        self.words.iter().all(|w| {
            let w = w.as_bytes();
            if w.contains(&b'*') || w.contains(&b'?') { like(&name, w) } else { name.windows(w.len()).any(|n| n == w) }
        })
    }
}

fn like(name: &[u8], pattern: &[u8]) -> bool {
    let (mut n, mut p, mut star) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == b'?' || c == name[n] => (n, p) = (n + 1, p + 1),
            _ => match &mut star {
                // the star takes one more
                Some((at, from)) => {
                    *from += 1;
                    (p, n) = (*at + 1, *from);
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_they_are_written() {
        set_german(true);
        assert_eq!([count(0), count(999), count(1234567)], ["0", "999", "1.234.567"]);
        assert_eq!([bytes(508), bytes(1024), bytes(1 << 30)], ["508 B", "1,0 KB", "1,0 GB"]);
        assert_eq!([bytes(1048575), bytes(5 << 50)], ["1,0 MB", "5120,0 TB"]);
        assert_eq!([files(1), files(2)], ["1 Datei", "2 Dateien"]);
    }

    #[cfg(windows)]
    #[test]
    fn reasons() {
        set_german(true);
        let say = |code| reason(&Error::from_raw_os_error(code));
        assert_eq!([2, 5].map(say), ["Das gibt es nicht (mehr).", "Der Zugriff ist gesperrt."]);
        assert_eq!([32, 33].map(say), ["Ein anderes Programm benutzt es gerade."; 2]);
        assert_eq!([53, 64, 67].map(say), ["Das Netzlaufwerk ist nicht erreichbar."; 3]);
    }

    #[test]
    fn dates() {
        set_german(true);
        // all at noon UTC, which is the same day from UTC-12 to UTC+11; the last is the last noon that fits
        assert_eq!(
            [0, 1_699_963_200, 1_709_208_000, 4_294_900_800].map(date),
            ["", "14.11.2023", "29.02.2024", "06.02.2106"]
        );
    }

    #[test]
    fn search() {
        let fits = |q: &str, n: &str| Query::new(q).fits(n.as_bytes());
        for (q, n) in [
            ("", "a"),
            ("urlaub 2026", "Bilder 2026 Urlaub.zip"),
            ("*.MP4", "film.mp4"),
            ("ü", "MÜLL"),
            ("a?c*", "abcdef"),
            ("*a*b", "xaab"),
            ("*", ""),
        ] {
            assert!(fits(q, n), "{q} {n}");
        }
        for (q, n) in [("urlaub 2025", "Urlaub 2026"), ("*.mp4", "film.mp4.txt"), ("a?c", "ac"), ("zu lang", "z")] {
            assert!(!fits(q, n), "{q} {n}");
        }
    }
}
