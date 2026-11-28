//! 棋譜の表示名: 省いた名前は表示の言語で補い，書き出しでは省いたままにする．

use rs_dots_and_boxes::game::Side;
use rs_dots_and_boxes::i18n::Lang;
use rs_dots_and_boxes::record::{parse, to_text};

#[test]
fn omitted_names_are_resolved_in_the_display_language() {
    let record = parse("first = human\nb2-c2\n").unwrap();
    assert_eq!(record.name(Side::Human, Lang::En), "You");
    assert_eq!(record.name(Side::Human, Lang::Ja), "あなた");
    assert_eq!(record.name(Side::Cpu, Lang::En), "CPU");
    assert_eq!(record.name(Side::Cpu, Lang::Ja), "CPU");
}

#[test]
fn serialization_omits_names_that_were_omitted() {
    let record = parse("b2-c2\n").unwrap();
    let text = to_text(&record);
    assert!(!text.contains("human ="), "{text}");
    assert!(!text.contains("cpu ="), "{text}");
    assert_eq!(parse(&text).unwrap(), record);
}

#[test]
fn serialization_preserves_custom_names() {
    let record = parse("human = Alice\ncpu = Bob\nb2-c2\n").unwrap();
    let text = to_text(&record);
    assert!(text.contains("human = Alice\n"), "{text}");
    assert!(text.contains("cpu   = Bob\n"), "{text}");
    assert_eq!(parse(&text).unwrap(), record);
}
