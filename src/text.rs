//! Checking that a quote an agent gives as evidence really is in a text.

/// A quote shorter than this, once normalised, proves too little.
const MIN_QUOTE_CHARS: usize = 12;

#[derive(Debug, PartialEq, Eq)]
pub enum Quote {
    Found,
    TooShort,
    Missing,
}

/// Lowercase, straighten quotes, drop markdown emphasis marks and collapse
/// whitespace, so that a quote matches despite line wrapping and formatting.
pub fn normalize(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter_map(|c| match c {
            '*' | '_' | '`' => None,
            '\u{2018}' | '\u{2019}' => Some('\''),
            '\u{201c}' | '\u{201d}' => Some('"'),
            other => Some(other),
        })
        .collect();
    cleaned
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Look for `quote` in a text that has already been through `normalize`.
pub fn find_quote(normalized_text: &str, quote: &str) -> Quote {
    let needle = normalize(quote);
    if needle.chars().count() < MIN_QUOTE_CHARS {
        Quote::TooShort
    } else if normalized_text.contains(&needle) {
        Quote::Found
    } else {
        Quote::Missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_ignores_wrapping_case_and_emphasis() {
        let source = normalize("We chose **Postgres**\nbecause we need `SKIP LOCKED`.\n");
        assert!(source.contains(&normalize("chose Postgres because we need SKIP  LOCKED")));
        assert!(!source.contains(&normalize("chose SQLite")));
        assert_eq!(normalize("\u{201c}It\u{2019}s fine\u{201d}"), "\"it's fine\"");
    }

    #[test]
    fn find_quote_needs_a_full_phrase_that_is_really_there() {
        let text = normalize("We chose **Postgres**\nover SQLite for the job queue.");
        assert_eq!(find_quote(&text, "chose postgres over  SQLite"), Quote::Found);
        assert_eq!(find_quote(&text, "chose MySQL over SQLite"), Quote::Missing);
        assert_eq!(find_quote(&text, "Postgres"), Quote::TooShort);
    }
}
