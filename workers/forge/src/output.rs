//! Build output on its way into the log: redacted, and without what is already there.

use ryokai_shared::redact::Redactor;

/// Longest log line kept.
///
/// Build tools emit single lines of several kilobytes — pip listing every version of
/// a package it could not match is four thousand characters of one line. Stored
/// whole, they bloat the table and make the log unreadable in a browser; truncated,
/// the useful part is the beginning.
const MAX_LINE_LENGTH: usize = 2000;

pub struct Output {
    redactor: Redactor,
    /// How many lines to come an earlier builder already stored.
    stored: u64,
}

impl Output {
    /// For output read from its beginning, of which `stored` lines are in the log.
    ///
    /// From its beginning even when most is stored, rather than from where the last
    /// builder stopped: if that was inside a private key, a redactor that had not seen
    /// the key begin would let the rest of it through.
    pub const fn new(stored: u64) -> Self {
        Self {
            redactor: Redactor::new(),
            stored,
        }
    }

    /// What to store for a line, if anything.
    ///
    /// Stored lines are counted after redaction, which drops some lines altogether,
    /// because that is what was counted when they were stored.
    pub fn next(&mut self, line: &str) -> Option<String> {
        let redacted = self.redactor.redact(line)?;
        if self.stored > 0 {
            self.stored -= 1;
            return None;
        }
        Some(truncate(&redacted))
    }
}

/// Keeps a log line to a readable length, saying so rather than cutting silently.
fn truncate(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_LENGTH {
        return line.to_owned();
    }

    let kept: String = line.chars().take(MAX_LINE_LENGTH).collect();
    format!("{kept}… [line truncated]")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: [&str; 7] = [
        "Installing",
        "-----BEGIN RSA PRIVATE KEY-----",
        "MIIEsecretsecretsecret",
        "c2VjcmV0c2VjcmV0c2VjcmV0",
        "-----END RSA PRIVATE KEY-----",
        "Building",
        "Done",
    ];

    fn read(stored: usize, lines: &[&str]) -> Vec<String> {
        let mut output = Output::new(stored as u64);
        lines.iter().filter_map(|line| output.next(line)).collect()
    }

    #[test]
    fn a_restart_anywhere_stores_every_line_once() {
        let whole = read(0, &BUILD);
        assert_eq!(whole.len(), 4);

        for stopped in 0..=BUILD.len() {
            let mut stored = read(0, &BUILD[..stopped]);
            stored.extend(read(stored.len(), &BUILD));
            assert_eq!(stored, whole, "stopped after {stopped} lines");
        }
    }

    #[test]
    fn a_restart_inside_a_private_key_does_not_store_the_rest_of_it() {
        for stopped in 0..=BUILD.len() {
            let before = read(0, &BUILD[..stopped]);
            let after = read(before.len(), &BUILD);
            assert!(
                after
                    .iter()
                    .all(|line| !line.contains("secret") && !line.contains("c2Vj")),
                "stopped after {stopped} lines: {after:?}"
            );
        }
    }

    #[test]
    fn a_long_line_is_cut_and_says_so() {
        let long = "word ".repeat(1000);
        assert!(read(0, &[&long])[0].ends_with("[line truncated]"));
    }
}
