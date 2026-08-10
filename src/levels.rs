// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! Level name normalization.
//!
//! Normalizes framework-specific level names to the canonical log-center names
//! used by the Python SDK, so cross-language level filters stay consistent.

/// Maps a raw level name to its canonical form.
///
/// Notably `WARN` becomes `WARNING` (Python logging style); an empty value
/// becomes `INFO`; everything else is upper-cased as-is.
pub fn canonical(raw: &str) -> String {
    if raw.is_empty() {
        return "INFO".to_string();
    }
    let upper = raw.to_ascii_uppercase();
    if upper == "WARN" {
        return "WARNING".to_string();
    }
    upper
}

#[cfg(test)]
mod tests {
    use super::canonical;

    #[test]
    fn empty_becomes_info() {
        assert_eq!(canonical(""), "INFO");
    }

    #[test]
    fn warn_becomes_warning() {
        assert_eq!(canonical("WARN"), "WARNING");
        assert_eq!(canonical("warn"), "WARNING");
    }

    #[test]
    fn already_canonical_stays() {
        assert_eq!(canonical("INFO"), "INFO");
        assert_eq!(canonical("ERROR"), "ERROR");
        assert_eq!(canonical("WARNING"), "WARNING");
        assert_eq!(canonical("DEBUG"), "DEBUG");
    }

    #[test]
    fn lowercase_is_upper_cased() {
        assert_eq!(canonical("info"), "INFO");
        assert_eq!(canonical("error"), "ERROR");
        assert_eq!(canonical("Trace"), "TRACE");
    }
}
