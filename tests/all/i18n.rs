//! 英日の文言の網羅．

use rs_dots_and_boxes::i18n::{Lang, Msg};

#[test]
fn language_defaults_toggles_and_parses_case_insensitively() {
    assert_eq!(Lang::default(), Lang::En);
    assert_eq!(Lang::En.toggle(), Lang::Ja);
    assert_eq!(Lang::Ja.toggle(), Lang::En);
    assert_eq!(Lang::from_str("en"), Some(Lang::En));
    assert_eq!(Lang::from_str("EN"), Some(Lang::En));
    assert_eq!(Lang::from_str("Ja"), Some(Lang::Ja));
    assert_eq!(Lang::from_str("fr"), None);
    assert_eq!(Lang::from_str(""), None);
}

#[test]
fn every_message_is_non_empty_and_translated() {
    let mut seen = std::collections::HashSet::new();
    assert!(Msg::ALL.len() > 100);
    for &message in Msg::ALL {
        assert!(seen.insert(message as usize), "duplicate message in Msg::ALL: {message:?}");
        let en = message.text(Lang::En);
        let ja = message.text(Lang::Ja);
        assert!(!en.is_empty(), "missing English text for {message:?}");
        assert!(!ja.is_empty(), "missing Japanese text for {message:?}");
        assert_ne!(en, ja, "untranslated message: {message:?}");
        // 日本語の文言は «、» «。» を使わない．
        assert!(!ja.contains('、') && !ja.contains('。'), "{message:?}: {ja}");
    }
}

#[test]
fn language_supplies_localized_names_and_formatted_messages() {
    assert_eq!(Lang::En.default_human_name(), "You");
    assert_eq!(Lang::Ja.default_human_name(), "あなた");
    assert_eq!(Lang::En.default_cpu_name(), "CPU");
    assert_eq!(Lang::En.move_line(7, "Alice", "a1-b1", 0), "Move 7: Alice a1-b1");
    assert_eq!(Lang::Ja.move_line(7, "Alice", "a1-b1", 2), "手数 7: Alice a1-b1 (+2)");
    assert_eq!(Lang::En.winner_line("Alice"), "Winner: Alice");
    assert_eq!(Lang::Ja.winner_line("Alice"), "勝者: Alice");
    assert_eq!(Lang::En.score("You", 3, "CPU", 2), "You 3 – CPU 2");
    assert_eq!(Lang::En.box_mark(true), "Y");
    assert_eq!(Lang::Ja.box_mark(true), "自");
    assert_eq!(Lang::Ja.box_mark(false), "C");
    assert_eq!(Lang::En.parity_line(16, 2, 18, true), "Dots+long: 16+2=18 even");
    assert_eq!(Lang::Ja.parity_line(16, 1, 17, false), "点+長い鎖: 16+1=17 奇数");
    assert_eq!(Lang::Ja.parity_guide("あなた", true), "目安: 先手（あなた）有利");
}
