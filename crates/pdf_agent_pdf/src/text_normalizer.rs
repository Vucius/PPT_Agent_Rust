pub fn normalize_text(raw: &str) -> String {
    raw
        .replace('\u{00AD}', "-")
        .replace('\u{2010}', "-")
        .replace('\u{2011}', "-")
        .replace('\u{2012}', "-")
        .replace('\u{2013}', "–")
        .replace('\u{2014}', "—")
        .replace('\u{201C}', "\"")
        .replace('\u{201D}', "\"")
        .replace('\u{2018}', "'")
        .replace('\u{2019}', "'")
        .replace('\u{00A0}', " ")
        .replace('\u{2003}', " ")
        .replace('\u{2002}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_garbled(text: &str) -> bool {
    let total_chars = text.chars().count();
    if total_chars == 0 {
        return true;
    }
    let replacement_count = text.chars().filter(|c| *c == '\u{FFFD}').count();
    let control_count = text.chars().filter(|c| c.is_control() && *c != '\n' && *c != '\r').count();
    (replacement_count + control_count) as f64 / total_chars as f64 > 0.3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_text() {
        let raw = "Hello\u{00A0}world \u{201C}test\u{201D}";
        let norm = normalize_text(raw);
        assert_eq!(norm, "Hello world \"test\"");
    }

    #[test]
    fn test_is_garbled() {
        assert!(!is_garbled("Normal document text"));
        assert!(is_garbled("\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}abc"));
    }
}
