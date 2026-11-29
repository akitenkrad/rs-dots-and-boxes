//! UI 基準（90×26．設計書 §5.1）: 文字の画面のテキストダンプを `tests/all/ui_baseline/{en,ja}/` と突き合わせる．
//! 段 2（画像）・段 3（結果画面）で文字の画面が変わっていないことを確かめるための基準．
//!
//! アニメーション・紙吹雪・探索は時刻と乱数に依存するので，局面は手を直接適用して作る．評価の欄は
//! 3×3 は全解析の表，5×5 は深さ固定の探索（時間制限なし）から作るので決定的．

use std::time::Duration;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use rs_dots_and_boxes::app::{Analysis, App, EdgeEvaluation, Screen};
use rs_dots_and_boxes::game::{BoardSize, Side, parse_edge};
use rs_dots_and_boxes::i18n::{Lang, Msg};
use rs_dots_and_boxes::record;
use rs_dots_and_boxes::search::{SearchLimits, search};
use rs_dots_and_boxes::solver;

use super::ui::render_at;

/// 基準の画面の大きさ（rs-nim・rs-connect-four と同じ 90×26．最大の 5×5 は 80×25 で収まる）．
pub(crate) const BASELINE_WIDTH: u16 = 90;
pub(crate) const BASELINE_HEIGHT: u16 = 26;

const NAMES: [&str; 5] = ["title", "playing", "playing_5x5", "game_over", "replay"];

fn played(lang: Lang, board: BoardSize, moves: &[&str]) -> App {
    let mut app = App::with_size(board).with_lang(lang);
    app.start();
    for name in moves {
        app.game.play(parse_edge(name, board).unwrap()).unwrap();
    }
    app
}

/// 基準の画面（タイトル・対局中 3×3・対局中 5×5・終局・リプレイの途中）．
pub(crate) fn baseline_screens(lang: Lang) -> Vec<(&'static str, App)> {
    let title = App::new().with_lang(lang);

    // 対局中 3×3: CPU が 1 箱取った後の人の手番．全解析の表で評価の欄を開く．
    let board = BoardSize::new(3, 3).unwrap();
    let mut playing = played(lang, board, &["a1-b1", "a1-a2", "b1-b2", "a2-b2", "c3-d3", "b3-b4", "d1-d2"]);
    assert_eq!(playing.game.to_move, Side::Human);
    playing.message = Msg::HumanTurn.text(lang).into();
    playing.cursor = parse_edge("b2-c2", board).unwrap();
    playing.show_evaluation = true;
    let table = solver::table(board).unwrap();
    playing.analysis = Analysis::Ready(EdgeEvaluation::from_table(&playing.game, &table));

    // 対局中 5×5: 深さ固定の探索で評価の欄を開く（推定なので値に ? が付く）．
    let board = BoardSize::new(5, 5).unwrap();
    let mut playing_5x5 = played(
        lang,
        board,
        &["c3-d3", "a1-b1", "e6-f6", "a1-a2", "b1-b2", "a2-b2", "f1-f2", "d4-d5", "a6-b6"],
    );
    assert_eq!(playing_5x5.game.to_move, Side::Human);
    playing_5x5.message = Msg::HumanTurn.text(lang).into();
    playing_5x5.cursor = parse_edge("c4-d4", board).unwrap();
    playing_5x5.show_evaluation = true;
    let result = search(&playing_5x5.game, SearchLimits::depth(2));
    playing_5x5.analysis = Analysis::Ready(EdgeEvaluation::from_search(&playing_5x5.game, &result));

    // 終局: 同梱の «双方最善» の 3×3 を最後まで指した直後（後手の CPU の 6–3）．
    let perfect = record::parse(include_str!("../../examples/records/perfect-3x3.dnbrec")).unwrap();
    let mut game_over = App::new().with_lang(lang);
    game_over.start();
    game_over.game = perfect.game_at(perfect.moves.len()).unwrap();
    game_over.screen = Screen::GameOver;
    game_over.message = Msg::CpuWins.text(lang).into();
    game_over.stats.losses = 1;
    // 結果画面の帯（全解析の表を引く理論値）．
    game_over.compute_result_trail_now();

    // リプレイ: 同梱の 5×5 の途中（`End` と `←` で移る．`→` は実時間のアニメーションを始めるので使わない）．
    let standard = record::parse(include_str!("../../examples/records/standard-5x5.dnbrec")).unwrap();
    let mut replay = App::new_replay(standard, Duration::from_millis(1_500), true, false, lang);
    replay.on_key(KeyEvent::from(KeyCode::End));
    for _ in 0..20 {
        replay.on_key(KeyEvent::from(KeyCode::Left));
    }

    vec![
        ("title", title),
        ("playing", playing),
        ("playing_5x5", playing_5x5),
        ("game_over", game_over),
        ("replay", replay),
    ]
}

fn baseline(lang: Lang, name: &str) -> &'static str {
    match (lang, name) {
        (Lang::En, "title") => include_str!("ui_baseline/en/title.txt"),
        (Lang::En, "playing") => include_str!("ui_baseline/en/playing.txt"),
        (Lang::En, "playing_5x5") => include_str!("ui_baseline/en/playing_5x5.txt"),
        (Lang::En, "game_over") => include_str!("ui_baseline/en/game_over.txt"),
        (Lang::En, "replay") => include_str!("ui_baseline/en/replay.txt"),
        (Lang::Ja, "title") => include_str!("ui_baseline/ja/title.txt"),
        (Lang::Ja, "playing") => include_str!("ui_baseline/ja/playing.txt"),
        (Lang::Ja, "playing_5x5") => include_str!("ui_baseline/ja/playing_5x5.txt"),
        (Lang::Ja, "game_over") => include_str!("ui_baseline/ja/game_over.txt"),
        (Lang::Ja, "replay") => include_str!("ui_baseline/ja/replay.txt"),
        _ => unreachable!("{name}"),
    }
}

#[test]
fn ui_text_dumps_match_the_baseline() {
    for lang in [Lang::En, Lang::Ja] {
        let screens = baseline_screens(lang);
        assert_eq!(screens.iter().map(|(name, _)| *name).collect::<Vec<_>>(), NAMES);
        for (name, app) in screens {
            let actual = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            let expected = baseline(lang, name);
            // 版の文字列（ビルドの git hash を含む）はタイトルの最後の行だけにあるので，その行は形だけ比べる．
            if name == "title" {
                let (actual_body, actual_last) = actual.trim_end_matches('\n').rsplit_once('\n').unwrap();
                let (expected_body, _) = expected.trim_end_matches('\n').rsplit_once('\n').unwrap();
                assert_eq!(actual_body, expected_body, "{lang:?} {name}");
                assert!(
                    actual_last.trim_end().ends_with(rs_dots_and_boxes::build_info::short_version()),
                    "{actual_last:?}"
                );
                continue;
            }
            assert_eq!(actual, expected, "{lang:?} {name}");
        }
    }
}

/// 基準を書き直す．文字の画面を意図して変えたときだけ `RS_DOTS_AND_BOXES_WRITE=1` を付けて使う
/// （付けなければ何も書かない．比べるのは [`ui_text_dumps_match_the_baseline`]）．
#[test]
#[ignore = "rewrites tests/all/ui_baseline/{en,ja}/*.txt with RS_DOTS_AND_BOXES_WRITE=1"]
fn write_ui_baselines() {
    if std::env::var_os("RS_DOTS_AND_BOXES_WRITE").is_none() {
        println!("set RS_DOTS_AND_BOXES_WRITE=1 to rewrite the UI baselines");
        return;
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/all/ui_baseline");
    for (lang, dir) in [(Lang::En, "en"), (Lang::Ja, "ja")] {
        for (name, app) in baseline_screens(lang) {
            let path = root.join(dir).join(format!("{name}.txt"));
            let mut text = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            if name == "title" {
                // 版の行は git hash を含むので，基準には版の番号だけを書く．
                let version = rs_dots_and_boxes::build_info::short_version();
                let plain = format!("v{}", env!("CARGO_PKG_VERSION"));
                text = text.replace(&format!("{version} "), &format!("{plain:>width$} ", width = version.chars().count()));
            }
            std::fs::write(&path, text).unwrap();
            println!("wrote {}", path.display());
        }
    }
}

#[test]
#[ignore = "prints the baseline screens"]
fn dump_ui_baselines() {
    for lang in [Lang::En, Lang::Ja] {
        for (name, app) in baseline_screens(lang) {
            println!("=== {lang:?} {name} ({BASELINE_WIDTH}x{BASELINE_HEIGHT}) ===");
            print!("{}", render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT));
        }
    }
}
