//! 画像方式の判定そのもののテストは term-graphics にある．ここではゲーム側のつなぎ目を確かめる．

use std::process::{Command, Stdio};

use rs_dots_and_boxes::app::{App, Screen};
use rs_dots_and_boxes::graphics::{CellPixels, GraphicsDetection, GraphicsMode, GraphicsReason, TerminalPixelSize};
use rs_dots_and_boxes::i18n::{GraphicsReasonText as _, Lang};

#[test]
fn embedded_version_has_the_title_screen_format() {
    let version = rs_dots_and_boxes::build_info::short_version();
    assert!(version.starts_with(concat!("v", env!("CARGO_PKG_VERSION"))), "{version}");
    assert_eq!(version.contains('('), version.contains(')'), "{version}");
}

#[test]
fn app_starts_without_images_and_keeps_the_detection_it_is_given() {
    let mut app = App::new();
    assert_eq!(app.graphics, GraphicsDetection::default());
    assert_eq!(app.graphics.mode, GraphicsMode::Off);
    assert_eq!(app.screen, Screen::Title);

    let detection = GraphicsDetection {
        mode: GraphicsMode::Sixel,
        cell_pixels: Some(CellPixels::new(8, 16)),
        reason: GraphicsReason::Detected(GraphicsMode::Sixel),
    };
    app.set_graphics_detection(detection.clone());
    assert_eq!(app.graphics, detection);

    // 端末の大きさが変わったら 1 セルの画素数を求め直す．
    app.update_graphics_cell_pixels(TerminalPixelSize {
        columns: 120,
        rows: 40,
        width: 1200,
        height: 800,
    });
    assert_eq!(app.graphics.cell_pixels, Some(CellPixels::new(10, 20)));
    assert_eq!(app.graphics.mode, GraphicsMode::Sixel);
}

#[test]
fn every_graphics_reason_has_english_and_japanese_text() {
    let reasons = [
        GraphicsReason::Disabled,
        GraphicsReason::NotTerminal,
        GraphicsReason::MultiplexerAuto,
        GraphicsReason::Detected(GraphicsMode::Kitty),
        GraphicsReason::Explicit(GraphicsMode::Sixel),
        GraphicsReason::ExplicitWithWindowSize,
        GraphicsReason::NoImageProtocol,
        GraphicsReason::QueryUnavailable,
        GraphicsReason::MissingCellSize(GraphicsMode::Iterm2),
    ];
    for reason in reasons {
        let en = reason.text(Lang::En);
        let ja = reason.text(Lang::Ja);
        assert!(!en.is_empty() && !ja.is_empty(), "{reason:?}");
        assert_ne!(en, ja, "{reason:?}");
    }
    assert!(GraphicsReason::Detected(GraphicsMode::Kitty).text(Lang::En).ends_with("kitty"));
    assert!(GraphicsReason::Explicit(GraphicsMode::Sixel).text(Lang::Ja).starts_with("sixel"));
    assert!(GraphicsReason::MissingCellSize(GraphicsMode::Iterm2).text(Lang::En).starts_with("iterm2"));
}

#[test]
fn graphics_command_reports_without_a_terminal() {
    for (args, expected) in [
        (
            vec!["graphics"],
            ["Protocol: off", "Reason: standard input or output is not connected to a terminal"],
        ),
        (
            vec!["--lang", "ja", "graphics", "--graphics", "off"],
            ["方式: off", "理由: --graphics off で画像の出力を止めています"],
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rs-dots-and-boxes"))
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8(output.stdout).unwrap();
        for line in expected {
            assert!(stdout.contains(line), "{args:?}\n{stdout}");
        }
        assert!(stdout.contains("TERM:"), "{stdout}");
    }
}

#[test]
fn graphics_command_rejects_new_game_options() {
    for args in [["--cols", "4", "graphics"], ["--record-dir", ".", "graphics"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_rs-dots-and-boxes"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be used with graphics"));
    }
}
