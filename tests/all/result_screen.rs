//! 結果画面（設計書 §5.4）: 右の列全体の結果の枠に見出し・カード・帯・凡例・悪手の数・キーが切れずに入ること，
//! 理論値と推定の凡例，«解析中…»，文字の帯の切り詰め，画像の縮図と帯が盤の画像と重ならないこと，
//! リプレイの結果の枠と，最後の局面から戻ったときの右の列．

use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use rs_dots_and_boxes::app::{App, ResultTrail, Screen};
use rs_dots_and_boxes::game::{BoardSize, Side};
use rs_dots_and_boxes::graphics::{CellPixels, GraphicsDetection, GraphicsMode, GraphicsReason};
use rs_dots_and_boxes::i18n::{Lang, Msg};
use rs_dots_and_boxes::record::Record;
use rs_dots_and_boxes::ui::{board_image_area, required_terminal_size, result_area};

use super::analysis::{random_game, sample};
use super::ui::{render_at, render_buffer_at};
use super::ui_regression::{BASELINE_HEIGHT, BASELINE_WIDTH};

fn graphics_on(app: &mut App) {
    app.set_graphics_detection(GraphicsDetection {
        mode: GraphicsMode::Kitty,
        cell_pixels: Some(CellPixels::new(9, 20)),
        reason: GraphicsReason::QueryUnavailable,
    });
}

/// 通常の対局を棋譜の最後まで進めた終局の画面（帯はこの場で求める）．
fn finished_normal(record: &Record, lang: Lang) -> App {
    let mut app = App::with_size(record.size).with_lang(lang);
    app.first = record.first;
    app.start();
    app.game = record.game_at(record.moves.len()).unwrap();
    app.screen = Screen::GameOver;
    app.message = match app.game.outcome() {
        Some(rs_dots_and_boxes::game::Outcome::Win(Side::Human)) => Msg::HumanWins,
        Some(rs_dots_and_boxes::game::Outcome::Win(Side::Cpu)) => Msg::CpuWins,
        _ => Msg::Draw,
    }
    .text(lang)
    .into();
    app.compute_result_trail_now();
    app
}

/// リプレイを最後の局面まで進めた画面（帯が届くまで待つ）．
fn finished_replay(record: Record, lang: Lang) -> App {
    let mut app = App::new_replay(record, Duration::from_millis(1_500), true, false, lang);
    app.on_key(KeyEvent::from(KeyCode::Char('G')));
    assert_eq!(app.screen, Screen::GameOver);
    assert!(app.wait_for_result_trail(Duration::from_secs(60)), "the band did not arrive");
    app
}

/// 結果の枠の内側の各行の文字列．
fn panel_rows(buffer: &Buffer, width: u16, height: u16) -> Vec<String> {
    let rect = result_area(Rect::new(0, 0, width, height));
    (rect.y + 1..rect.bottom() - 1)
        .map(|y| {
            let mut row = String::new();
            let mut x = rect.x + 1;
            while x < rect.right() - 1 {
                let symbol = buffer[(x, y)].symbol();
                row.push_str(symbol);
                // 全角の字は 2 列を占め，次のセルは空なので飛ばす．
                x += (ratatui::text::Line::raw(symbol).width() as u16).max(1);
            }
            row
        })
        .collect()
}

fn panel_text(app: &App, width: u16, height: u16) -> String {
    panel_rows(&render_buffer_at(app, width, height), width, height).join("\n")
}

/// 結果の枠に出るはずの文言（キー・凡例・悪手の数）．
fn expected_words(app: &App, estimate: bool) -> Vec<&'static str> {
    let lang = app.lang;
    let mut words = vec![
        Msg::Blunders.text(lang),
        Msg::Blunder.text(lang),
        Msg::Title.text(lang),
        Msg::End.text(lang),
    ];
    if app.replay().is_some() {
        words.extend([Msg::BackOne.text(lang), Msg::Beginning.text(lang), "←"]);
    } else {
        words.extend([
            Msg::NewGame.text(lang),
            Msg::Save.text(lang),
            "Enter",
            Msg::SessionScore.text(lang),
            Msg::Difficulty.text(lang),
        ]);
    }
    if estimate {
        words.extend([
            Msg::Estimate.text(lang),
            Msg::Ahead.text(lang),
            Msg::TrailEven.text(lang),
            Msg::Behind.text(lang),
        ]);
    } else {
        words.extend([
            Msg::Solved.text(lang),
            Msg::TrailWin.text(lang),
            Msg::TrailDraw.text(lang),
            Msg::TrailLoss.text(lang),
        ]);
    }
    words
}

#[test]
fn every_word_and_key_of_the_result_panel_fits_at_the_baseline_size() {
    for lang in [Lang::En, Lang::Ja] {
        let screens = [
            (finished_normal(&sample("perfect-3x3"), lang), false),
            (finished_normal(&sample("standard-5x5"), lang), true),
            (finished_normal(&sample("small-2x2"), lang), false),
            (finished_replay(sample("perfect-3x3"), lang), false),
            (finished_replay(sample("standard-5x5"), lang), true),
        ];
        for (app, estimate) in screens {
            // `render_at` は 90 列を超える行が無いことも確かめる．
            render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            for word in expected_words(&app, estimate) {
                assert!(text.contains(word), "{lang:?} {:?}: {word:?} missing in\n{text}", app.game.size);
            }
            assert!(text.contains(&app.message), "{lang:?}: headline");
            assert!(text.contains(&app.lang.board_card(app.game.size.cols, app.game.size.rows)));
            assert!(text.contains(&app.lang.moves_count(app.game.history.len())));
            // 通常の対局は難しさと通算成績を出し，リプレイは出さない．
            assert_eq!(
                text.contains(Msg::SessionScore.text(lang)),
                app.replay().is_none(),
                "{lang:?} session score"
            );
            // 右の列の状況・棋譜の欄は出さない．
            assert!(!text.contains(Msg::MoveLog.text(lang)));
            let full = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            assert!(
                !full.contains(&format!(" {} ", Msg::MoveLog.text(lang))),
                "{lang:?} move log beside the result"
            );
            assert!(
                !full.contains(&format!(" {} ", Msg::Status.text(lang))),
                "{lang:?} status beside the result"
            );
        }
    }
}

#[test]
fn analysing_placeholder_until_the_band_arrives() {
    for lang in [Lang::En, Lang::Ja] {
        let mut app = finished_normal(&sample("standard-5x5"), lang);
        app.result_trail = ResultTrail::Solving;
        let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        assert!(text.contains(Msg::Analyzing.text(lang)), "{text}");
        assert!(!text.contains(Msg::Blunders.text(lang)));
        // 凡例は «推定» のまま出す．
        assert!(text.contains(Msg::Estimate.text(lang)));
    }
}

#[test]
fn text_band_has_one_mark_per_edge_and_drops_the_front_of_long_games() {
    // 3×3 の 24 手は全部入る．
    let app = finished_normal(&sample("perfect-3x3"), Lang::En);
    let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
    let band = text.lines().find(|line| line.contains('■') && !line.contains(':')).unwrap();
    assert_eq!(band.matches('■').count() + band.matches('▲').count(), 24, "{band}");
    assert!(!band.contains('…'));

    // 両方の側が悪手を指した対局は悪手の位置に ▲．
    let record = super::result_images::blunder_game();
    let app = finished_normal(&record, Lang::En);
    let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
    let band = text.lines().find(|line| line.contains('▲') && !line.contains("blunder")).unwrap();
    let ResultTrail::Ready(trail) = &app.result_trail else { panic!() };
    let marks: String = band.chars().filter(|c| *c == '■' || *c == '▲').collect();
    let expected: String = trail.points.iter().map(|point| if point.blunder { '▲' } else { '■' }).collect();
    assert_eq!(marks, expected);

    // 5×5 の 60 手は幅 26 に入らないので，前を省いて «…» と最後の 25 手．
    let app = finished_normal(&random_game(1), Lang::En);
    let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
    let band = text.lines().find(|line| line.starts_with('…')).expect("ellipsis");
    assert_eq!(band.matches('■').count() + band.matches('▲').count(), 25, "{band}");
    let ResultTrail::Ready(trail) = &app.result_trail else { panic!() };
    let expected: String = trail.points[35..].iter().map(|point| if point.blunder { '▲' } else { '■' }).collect();
    assert_eq!(band.chars().skip(1).filter(|c| *c == '■' || *c == '▲').collect::<String>(), expected);
}

#[test]
fn blunder_counts_are_shown_per_side() {
    let record = super::result_images::blunder_game();
    for lang in [Lang::En, Lang::Ja] {
        let app = finished_normal(&record, lang);
        let ResultTrail::Ready(trail) = &app.result_trail else { panic!() };
        let counts = rs_dots_and_boxes::analysis::blunder_counts(&trail.points);
        let text = panel_text(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        let line = text.lines().find(|line| line.contains(Msg::Blunders.text(lang))).unwrap();
        let human = format!("{} {}", Side::Human.label(lang), counts.human);
        let cpu = format!("CPU {}", counts.cpu);
        assert!(line.contains(&human) && line.contains(&cpu), "{lang:?}: {line}");
        // 表示する側（人間）が先．
        assert!(line.find(&human).unwrap() < line.find(&cpu).unwrap());
    }
}

#[test]
fn result_images_stay_inside_the_result_panel_and_off_the_board_image() {
    let sizes = [(2, 2), (3, 3), (5, 5), (5, 2), (2, 5), (4, 4)];
    for (cols, rows) in sizes {
        let board = BoardSize::new(cols, rows).unwrap();
        let (min_width, min_height) = required_terminal_size(board);
        for (width, height) in [
            (min_width, min_height),
            (BASELINE_WIDTH, BASELINE_HEIGHT),
            (min_width + 23, min_height + 9),
            (120, 40),
        ] {
            if width < min_width || height < min_height {
                continue;
            }
            let area = Rect::new(0, 0, width, height);
            let board_rect = board_image_area(area, board);
            let result = result_area(area);
            assert!(!board_rect.intersects(result), "{board:?} {width}x{height}: {board_rect:?} {result:?}");
            assert!(board_rect.right() <= result.x);

            let record = Record {
                size: board,
                first: Side::Human,
                names: [None, None],
                moves: (0..board.edges()).collect(),
            };
            let mut app = finished_normal(&record, Lang::En);
            let text = render_buffer_at(&app, width, height);
            graphics_on(&mut app);
            let image = render_buffer_at(&app, width, height);
            // 縮図と帯の 2 枚を作った．
            assert_eq!(app.result_images.borrow().build_count(), 2, "{board:?} {width}x{height}");
            // 結果の枠の外（盤の画像を除く）は文字の描画と同じ．
            for y in 0..height {
                for x in 0..width {
                    let position = (x, y).into();
                    if result.contains(position) || board_rect.contains(position) {
                        continue;
                    }
                    assert_eq!(image[(x, y)].symbol(), text[(x, y)].symbol(), "{board:?} {width}x{height} ({x}, {y})");
                }
            }
            // 画像の帯の領域には文字の帯の «■» を書かない．
            let rows = panel_rows(&image, width, height);
            assert!(rows.iter().all(|row| !row.contains("■■")), "{board:?}: text band under the image");
            assert!(
                panel_rows(&text, width, height).iter().any(|row| row.contains("■■")),
                "{board:?}: no text band without images"
            );
            // カードは縮図の右（左端から 8 列＋1 列空けて）．
            let panel = result_area(area);
            let board_x = (panel.y..panel.bottom())
                .flat_map(|y| (panel.x..panel.right() - 1).map(move |x| (x, y)))
                .find(|&(x, y)| image[(x, y)].symbol() == "B" && image[(x + 1, y)].symbol() == "o")
                .map(|(x, _)| x)
                .expect("card");
            assert_eq!(board_x, panel.x + 1 + 9, "{board:?} {width}x{height}");
        }
    }
}

#[test]
fn replay_result_panel_and_back_to_the_side_column() {
    for lang in [Lang::En, Lang::Ja] {
        let mut app = finished_replay(sample("perfect-3x3"), lang);
        let text = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        assert!(text.contains(Msg::BackOne.text(lang)));
        assert!(!text.contains(&format!(" {} ", Msg::MoveLog.text(lang))));
        // 帯は先手（Alice）から見る．
        let ResultTrail::Ready(trail) = &app.result_trail else { panic!() };
        assert_eq!(trail.perspective, Side::Human);
        assert!(!trail.estimate);
        // ← で 1 手戻ると元の右の列（状況・棋譜）に戻り，帯は捨てる．
        app.on_key(KeyEvent::from(KeyCode::Left));
        assert_eq!(app.screen, Screen::Playing);
        assert_eq!(app.result_trail, ResultTrail::Idle);
        let text = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        assert!(text.contains(&format!(" {} ", Msg::MoveLog.text(lang))), "{text}");
        assert!(text.contains(&format!(" {} ", Msg::Status.text(lang))));
        assert!(!text.contains(Msg::BackOne.text(lang)));
    }
}

#[test]
#[ignore = "prints the result screens at 90x26 without images"]
fn dump_result_screens() {
    for lang in [Lang::En, Lang::Ja] {
        let screens = [
            ("normal 3x3", finished_normal(&sample("perfect-3x3"), lang)),
            ("normal 5x5", finished_normal(&sample("standard-5x5"), lang)),
            ("replay 3x3", finished_replay(sample("perfect-3x3"), lang)),
            ("replay 5x5", finished_replay(sample("standard-5x5"), lang)),
        ];
        for (name, app) in screens {
            println!("=== {lang:?} {name} ({BASELINE_WIDTH}x{BASELINE_HEIGHT}) ===");
            print!("{}", render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT));
        }
    }
}
