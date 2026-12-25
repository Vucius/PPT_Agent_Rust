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

fn is_pua_or_noncharacter(c: char) -> bool {
    let code = c as u32;
    (0xE000..=0xF8FF).contains(&code)
        || (0xF0000..=0xFFFFD).contains(&code)
        || (0x100000..=0x10FFFD).contains(&code)
        || (0xFDD0..=0xFDEF).contains(&code)
        || code == 0xFFFE
        || code == 0xFFFF
}

/// Computes an estimated corruption/gibberish ratio in `[0.0, 1.0]` for extracted PDF text.
pub fn garbled_ratio(text: &str) -> f64 {
    let non_ws: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if non_ws.is_empty() {
        return 1.0;
    }

    let mut bad_count = 0usize;
    let mut readable_count = 0usize;

    for &c in &non_ws {
        if c == '\u{FFFD}'
            || (c.is_control() && c != '\n' && c != '\r' && c != '\t')
            || is_pua_or_noncharacter(c)
        {
            bad_count += 1;
        } else if c.is_alphanumeric() || is_common_punctuation(c) {
            readable_count += 1;
        }
    }

    let hard_bad_ratio = bad_count as f64 / non_ws.len() as f64;
    let unreadable_ratio = 1.0 - (readable_count as f64 / non_ws.len() as f64);
    hard_bad_ratio.max(if non_ws.len() >= 8 && unreadable_ratio > 0.65 {
        unreadable_ratio
    } else {
        hard_bad_ratio
    })
}

fn is_common_punctuation(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}'
            | '-' | '–' | '—' | '_' | '/' | '\\' | '+' | '=' | '*' | '&' | '%' | '$' | '#'
            | '@' | '<' | '>' | '|' | '~' | '`'
            | '。' | '，' | '、' | '；' | '：' | '？' | '！' | '（' | '）' | '【' | '】'
            | '《' | '》' | '“' | '”' | '‘' | '’' | '—' | '…' | '·'
    )
}

pub fn is_garbled(text: &str) -> bool {
    garbled_ratio(text) > 0.30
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
        assert!(!is_garbled("中文排版与 English 混排测试（2026）！"));
        assert!(is_garbled("\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}abc"));
        assert!(is_garbled("\u{E001}\u{E002}\u{E003}\u{E004}ab"));
    }
}
