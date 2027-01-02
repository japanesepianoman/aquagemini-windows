//! Trailing voice-send command parser distinguishing normal Enter vs Ctrl+Enter.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendAction {
    None,
    Enter,
    CtrlEnter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceCommandResult {
    pub text: String,
    pub action: SendAction,
}

const BUILTIN_CTRL_ENTER_ALIASES: &[&str] = &[
    "コントロール送信",
    "コントロールエンター",
    "コントロールで送信",
    "ctrl送信",
    "ctrl enter",
    "ctrl+enter",
    "ctrl send",
];

const BUILTIN_ENTER_ALIASES: &[&str] = &["送信して", "エンター送信", "send it"];

fn is_trailing_ignorable(c: char) -> bool {
    c.is_whitespace() || matches!(c, '。' | '.' | '！' | '!' | '？' | '?' | '、' | ',')
}

/// Strips a case-insensitive trailing keyword from `haystack` (Unicode-safe),
/// enforcing an ASCII word boundary when the keyword starts with an ASCII alphanumeric char.
fn strip_suffix_ci<'a>(haystack: &'a str, keyword: &str) -> Option<&'a str> {
    let kw_trimmed = keyword.trim_end_matches(is_trailing_ignorable).trim();
    if kw_trimmed.is_empty() {
        return None;
    }

    let needle_chars: Vec<char> = kw_trimmed.chars().flat_map(|c| c.to_lowercase()).collect();
    if needle_chars.is_empty() {
        return None;
    }

    let mut hay_chars: Vec<(usize, char)> = Vec::new();
    for (byte_idx, ch) in haystack.char_indices() {
        for lc in ch.to_lowercase() {
            hay_chars.push((byte_idx, lc));
        }
    }

    if hay_chars.len() < needle_chars.len() {
        return None;
    }

    let start_pos = hay_chars.len() - needle_chars.len();
    for (i, &nc) in needle_chars.iter().enumerate() {
        if hay_chars[start_pos + i].1 != nc {
            return None;
        }
    }

    let split_byte = hay_chars[start_pos].0;
    // Prevent splitting inside a single multi-char lowercased codepoint.
    if start_pos > 0 && hay_chars[start_pos - 1].0 == split_byte {
        return None;
    }

    let prefix = &haystack[..split_byte];

    // If the keyword starts with an ASCII alphanumeric character (e.g. "send it", "ctrl enter"),
    // ensure it doesn't match the tail of another ASCII word (e.g. "resend it").
    if let Some(first_kw_ch) = kw_trimmed.chars().next() {
        if first_kw_ch.is_ascii_alphanumeric() {
            if let Some(prev_ch) = prefix.chars().next_back() {
                if prev_ch.is_ascii_alphanumeric() {
                    return None;
                }
            }
        }
    }

    Some(prefix)
}

fn clean_remaining_text(prefix: &str) -> String {
    // Remove whitespace and pause/separator commas directly before the spoken command,
    // while preserving normal sentence-ending punctuation (。 . ！ ! ？ ?).
    let trimmed = prefix.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '、' | ','));
    trimmed.to_string()
}

fn build_candidates<'a>(custom_keyword: &'a str, builtins: &'a [&'a str]) -> Vec<&'a str> {
    let mut candidates: Vec<&'a str> = Vec::with_capacity(builtins.len() + 1);
    let custom = custom_keyword.trim();
    if !custom.is_empty() {
        candidates.push(custom);
    }
    for &alias in builtins {
        if !candidates.iter().any(|c| c.eq_ignore_ascii_case(alias)) {
            candidates.push(alias);
        }
    }
    // Check longer phrases first within the same action group.
    candidates.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
    candidates
}

/// Detects a trailing voice-send command and strips it from `text`.
///
/// Checks `CtrlEnter` keywords before `Enter` keywords so longer commands such as
/// `コントロール送信` are never swallowed by shorter Enter keywords like `送信`.
pub fn parse_voice_send_command(
    text: &str,
    enter_keyword: &str,
    ctrl_enter_keyword: &str,
) -> VoiceCommandResult {
    let trimmed = text.trim_end_matches(is_trailing_ignorable);
    if trimmed.is_empty() {
        return VoiceCommandResult {
            text: text.to_string(),
            action: SendAction::None,
        };
    }

    // 1. Check Ctrl+Enter commands first.
    let ctrl_candidates = build_candidates(ctrl_enter_keyword, BUILTIN_CTRL_ENTER_ALIASES);
    for kw in ctrl_candidates {
        if let Some(prefix) = strip_suffix_ci(trimmed, kw) {
            return VoiceCommandResult {
                text: clean_remaining_text(prefix),
                action: SendAction::CtrlEnter,
            };
        }
    }

    // 2. Check normal Enter commands next.
    let enter_candidates = build_candidates(enter_keyword, BUILTIN_ENTER_ALIASES);
    for kw in enter_candidates {
        if let Some(prefix) = strip_suffix_ci(trimmed, kw) {
            return VoiceCommandResult {
                text: clean_remaining_text(prefix),
                action: SendAction::Enter,
            };
        }
    }

    VoiceCommandResult {
        text: text.to_string(),
        action: SendAction::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEF_ENTER: &str = "送信して";
    const DEF_CTRL_ENTER: &str = "コントロール送信";

    #[test]
    fn japanese_enter_with_sentence_punctuation() {
        let res = parse_voice_send_command(
            "明日の会議は10時からです。送信して。",
            DEF_ENTER,
            DEF_CTRL_ENTER,
        );
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "明日の会議は10時からです。");
    }

    #[test]
    fn japanese_enter_with_comma_separator() {
        let res = parse_voice_send_command("お疲れ様です、送信して！", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "お疲れ様です");
    }

    #[test]
    fn japanese_enter_builtin_alias() {
        let res =
            parse_voice_send_command("確認しました エンター送信。", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "確認しました");
    }

    #[test]
    fn japanese_ctrl_enter_aliases() {
        let cases = [
            ("テスト完了。コントロール送信。", "テスト完了。"),
            ("よろしくお願いします、コントロールエンター！", "よろしくお願いします"),
            ("問題ありません。コントロールで送信", "問題ありません。"),
            ("了解です ctrl送信。", "了解です"),
            ("了解ですCTRL送信！", "了解です"),
        ];
        for (input, expected_text) in cases {
            let res = parse_voice_send_command(input, DEF_ENTER, DEF_CTRL_ENTER);
            assert_eq!(res.action, SendAction::CtrlEnter, "input: {input}");
            assert_eq!(res.text, expected_text, "input: {input}");
        }
    }

    #[test]
    fn english_enter_and_ctrl_enter_case_insensitive() {
        let res = parse_voice_send_command("Hello world, Send It!", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "Hello world");

        let res2 = parse_voice_send_command("Deploy ready. CTRL+ENTER.", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res2.action, SendAction::CtrlEnter);
        assert_eq!(res2.text, "Deploy ready.");

        let res3 = parse_voice_send_command("Ship it now Ctrl Enter?", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res3.action, SendAction::CtrlEnter);
        assert_eq!(res3.text, "Ship it now");

        let res4 = parse_voice_send_command("Looks good, ctrl send!", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res4.action, SendAction::CtrlEnter);
        assert_eq!(res4.text, "Looks good");
    }

    #[test]
    fn ctrl_enter_takes_precedence_over_short_enter_keyword() {
        // Even if user sets enter_keyword to "送信", "コントロール送信" must match CtrlEnter first.
        let res = parse_voice_send_command("提出します。コントロール送信。", "送信", "コントロール送信");
        assert_eq!(res.action, SendAction::CtrlEnter);
        assert_eq!(res.text, "提出します。");

        // Plain "送信" still triggers Enter.
        let res2 = parse_voice_send_command("提出します。送信。", "送信", "コントロール送信");
        assert_eq!(res2.action, SendAction::Enter);
        assert_eq!(res2.text, "提出します。");
    }

    #[test]
    fn custom_keywords_work() {
        let res = parse_voice_send_command("会議メモです。ポストして！", "ポストして", "強制送信");
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "会議メモです。");

        let res2 = parse_voice_send_command("会議メモです、強制送信。", "ポストして", "強制送信");
        assert_eq!(res2.action, SendAction::CtrlEnter);
        assert_eq!(res2.text, "会議メモです");
    }

    #[test]
    fn command_only_returns_empty_text_with_action() {
        let res = parse_voice_send_command("送信して。", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "");

        let res2 = parse_voice_send_command("  コントロール送信！ ", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res2.action, SendAction::CtrlEnter);
        assert_eq!(res2.text, "");

        let res3 = parse_voice_send_command("send it...", DEF_ENTER, DEF_CTRL_ENTER);
        assert_eq!(res3.action, SendAction::Enter);
        assert_eq!(res3.text, "");
    }

    #[test]
    fn non_matching_normal_text_is_preserved() {
        let cases = [
            "明日の資料を送信しておきました。",
            "送信してと言われました。",
            "Please resend it tomorrow",
            "Please resend it",
            "普通の文章です。",
            "",
            "   ",
        ];
        for input in cases {
            let res = parse_voice_send_command(input, DEF_ENTER, DEF_CTRL_ENTER);
            assert_eq!(res.action, SendAction::None, "input: {input}");
            assert_eq!(res.text, input, "input: {input}");
        }
    }

    #[test]
    fn empty_custom_keywords_still_use_builtins() {
        let res = parse_voice_send_command("完了しました。送信して。", "", "");
        assert_eq!(res.action, SendAction::Enter);
        assert_eq!(res.text, "完了しました。");

        let res2 = parse_voice_send_command("完了しました。コントロール送信。", "", "");
        assert_eq!(res2.action, SendAction::CtrlEnter);
        assert_eq!(res2.text, "完了しました。");
    }
}
