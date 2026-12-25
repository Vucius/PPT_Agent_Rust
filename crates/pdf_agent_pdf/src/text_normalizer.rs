/// Maps common Unicode Kangxi Radicals (`\u{2F00}..=\u{2FDF}`) emitted by macOS/PingFang
/// PDF ToUnicode CMaps back to their standard CJK Unified Ideographs, and normalizes
/// halfwidth CJK punctuation.
fn normalize_cjk_compat_char(c: char) -> char {
    match c {
        '\u{FF61}' => '。',
        '\u{FF64}' => '、',
        // CJK Radicals Supplement (U+2E80..=U+2EFF) emitted by macOS/PingFang PDF fonts
        '\u{2E97}' => '心',
        '\u{2E98}' => '手',
        '\u{2EA1}' => '水',
        '\u{2EA8}' => '犬',
        '\u{2EB8}' => '艸',
        '\u{2EC4}' => '西',
        '\u{2EC5}' => '见',
        '\u{2EC8}' => '言',
        '\u{2ECD}' => '足',
        '\u{2ECF}' => '车',
        '\u{2ED3}' => '长',
        '\u{2ED4}' => '门',
        '\u{2ED8}' => '青',
        '\u{2ED9}' => '韦',
        '\u{2EDA}' => '页',
        '\u{2EDB}' => '风',
        '\u{2EDC}' => '飞',
        '\u{2EDD}' => '食',
        '\u{2EE1}' => '马',
        '\u{2EE4}' => '鬼',
        '\u{2EE5}' => '鱼',
        '\u{2EE6}' => '鸟',
        '\u{2EE8}' => '麦',
        '\u{2EE9}' => '黄',
        '\u{2EEB}' => '齐',
        '\u{2EEC}' => '齿',
        '\u{2EED}' => '龙',
        // Kangxi Radicals (U+2F00..=U+2FDF)
        '\u{2F00}' => '一',
        '\u{2F08}' => '人',
        '\u{2F0A}' => '入',
        '\u{2F0B}' => '八',
        '\u{2F11}' => '刀',
        '\u{2F12}' => '力',
        '\u{2F17}' => '十',
        '\u{2F1D}' => '又',
        '\u{2F1E}' => '口',
        '\u{2F1F}' => '囗',
        '\u{2F20}' => '土',
        '\u{2F24}' => '大',
        '\u{2F25}' => '女',
        '\u{2F26}' => '子',
        '\u{2F28}' => '寸',
        '\u{2F29}' => '小',
        '\u{2F2D}' => '山',
        '\u{2F2F}' => '工',
        '\u{2F30}' => '己',
        '\u{2F32}' => '干',
        '\u{2F34}' => '广',
        '\u{2F38}' => '弓',
        '\u{2F3C}' => '心',
        '\u{2F3E}' => '户',
        '\u{2F3F}' => '手',
        '\u{2F42}' => '文',
        '\u{2F45}' => '方',
        '\u{2F47}' => '日',
        '\u{2F49}' => '月',
        '\u{2F4A}' => '木',
        '\u{2F4C}' => '止',
        '\u{2F4F}' => '比',
        '\u{2F54}' => '水',
        '\u{2F55}' => '火',
        '\u{2F5A}' => '片',
        '\u{2F63}' => '生',
        '\u{2F64}' => '用',
        '\u{2F65}' => '田',
        '\u{2F69}' => '白',
        '\u{2F6C}' => '目',
        '\u{2F6F}' => '石',
        '\u{2F70}' => '示',
        '\u{2F72}' => '禾',
        '\u{2F74}' => '立',
        '\u{2F75}' => '竹',
        '\u{2F76}' => '米',
        '\u{2F7C}' => '老',
        '\u{2F7F}' => '耳',
        '\u{2F81}' => '肉',
        '\u{2F83}' => '自',
        '\u{2F84}' => '至',
        '\u{2F8A}' => '行',
        '\u{2F8B}' => '衣',
        '\u{2F8D}' => '西',
        '\u{2F92}' => '言',
        '\u{2F9A}' => '走',
        '\u{2F9B}' => '足',
        '\u{2F9C}' => '身',
        '\u{2F9E}' => '辛',
        '\u{2FA0}' => '辵',
        '\u{2FA3}' => '里',
        '\u{2FA4}' => '金',
        '\u{2FA5}' => '长',
        '\u{2FA6}' => '门',
        '\u{2FAC}' => '雨',
        '\u{2FAE}' => '非',
        '\u{2FAF}' => '面',
        '\u{2FB3}' => '音',
        '\u{2FB4}' => '页',
        '\u{2FB5}' => '风',
        '\u{2FB6}' => '飞',
        '\u{2FB7}' => '食',
        '\u{2FB8}' => '首',
        '\u{2FB9}' => '香',
        '\u{2FBA}' => '马',
        '\u{2FBC}' => '高',
        '\u{2FC2}' => '鱼',
        '\u{2FC3}' => '鸟',
        '\u{2FC7}' => '黄',
        '\u{2FCA}' => '黑',
        other => other,
    }
}

pub fn normalize_text(raw: &str) -> String {
    let mapped: String = raw.chars().map(normalize_cjk_compat_char).collect();
    mapped
        .replace(['\u{00AD}', '\u{2010}', '\u{2011}', '\u{2012}'], "-")
        .replace(['\u{201C}', '\u{201D}'], "\"")
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{00A0}', '\u{2003}', '\u{2002}'], " ")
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
            | '《' | '》' | '“' | '”' | '‘' | '’' | '…' | '·'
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

        // CJK Kangxi radicals & Radicals Supplement (emitted by macOS PingFang CMaps)
        let cjk_raw = "原\u{2F63}中\u{2F42}全\u{2EDA}\u{FF61}";
        assert_eq!(normalize_text(cjk_raw), "原生中文全页。");
    }

    #[test]
    fn test_is_garbled() {
        assert!(!is_garbled("Normal document text"));
        assert!(!is_garbled("中文排版与 English 混排测试（2026）！"));
        assert!(is_garbled("\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}abc"));
        assert!(is_garbled("\u{E001}\u{E002}\u{E003}\u{E004}ab"));
    }
}
