//! 画像を使うときの画面: 点・辺・箱とタイトルロゴの領域には文字を書かず，行と列のラベル・下の案内の行
//! （カーソルの辺と値）・右の列は文字のまま出す．
//!
//! 画素そのもののテストは `src/ui/board_image.rs`・`src/ui/title_image.rs` の単体テストにある．

use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use rs_dots_and_boxes::app::{App, Hint, Particle, Screen, Stroke};
use rs_dots_and_boxes::game::{BoardSize, Side, edge_name, parse_edge};
use rs_dots_and_boxes::graphics::{CellPixels, GraphicsDetection, GraphicsMode, GraphicsReason};
use rs_dots_and_boxes::i18n::Lang;
use rs_dots_and_boxes::ui::board_image::board_cells;
use rs_dots_and_boxes::ui::{board_block_size, required_terminal_size, result_area};

use super::ui::{render_at, render_buffer_at};
use super::ui_regression::{BASELINE_HEIGHT, BASELINE_WIDTH, baseline_screens};

/// 文字の描画で点・辺・箱に書く字．
const BOARD_GLYPHS: [&str; 6] = ["●", "─", "│", "·", "Y", "自"];
/// 右の列の幅（`ui/mod.rs` の `SIDE_WIDTH`）．
const SIDE_WIDTH: u16 = 28;

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn graphics_on(app: &mut App) {
    app.set_graphics_detection(GraphicsDetection {
        mode: GraphicsMode::Kitty,
        cell_pixels: Some(CellPixels::new(9, 20)),
        reason: GraphicsReason::QueryUnavailable,
    });
}

/// 盤の領域（行番号・列名・案内の行を含む．文字の描画と同じ計算）．
fn board_content(width: u16, height: u16, board: BoardSize) -> Rect {
    let area = Rect::new(0, 3, width - SIDE_WIDTH, height - 7);
    let (w, h) = board_block_size(board);
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

/// 点・辺・箱の画像の領域: 左上の点のセル（行番号の右，列名の下）から `6C+1` × `3R+1` セル．
fn image_rect(width: u16, height: u16, board: BoardSize) -> Rect {
    let content = board_content(width, height, board);
    let (columns, rows) = board_cells(board);
    Rect::new(content.x + 3, content.y + 1, columns, rows)
}

/// 領域の中で，文字の点・辺・箱の印を持つセルの数．
fn text_board_cells(buffer: &Buffer, rect: Rect) -> usize {
    (rect.y..rect.bottom())
        .flat_map(|y| (rect.x..rect.right()).map(move |x| (x, y)))
        .filter(|&(x, y)| BOARD_GLYPHS.contains(&buffer[(x, y)].symbol()) || buffer[(x, y)].symbol() == "C")
        .count()
}

/// 領域の外のセルの字がすべて同じか．
fn same_outside(image: &Buffer, text: &Buffer, rect: Rect) -> Result<(), String> {
    same_outside_all(image, text, &[rect])
}

/// どの領域にも入らないセルの字がすべて同じか．
fn same_outside_all(image: &Buffer, text: &Buffer, rects: &[Rect]) -> Result<(), String> {
    let area = text.area;
    for y in 0..area.height {
        for x in 0..area.width {
            if rects.iter().any(|rect| rect.contains((x, y).into())) {
                continue;
            }
            if image[(x, y)].symbol() != text[(x, y)].symbol() {
                return Err(format!("({x}, {y}): {:?} != {:?}", image[(x, y)].symbol(), text[(x, y)].symbol()));
            }
        }
    }
    Ok(())
}

fn row_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect()
}

/// 人の手番の対局（箱を 1 つ CPU が取った後）．
fn playing_app(board: BoardSize, lang: Lang) -> App {
    let mut app = App::with_size(board).with_lang(lang);
    app.start();
    for name in ["a1-b1", "a1-a2", "b1-b2", "a2-b2", "b2-c2"] {
        app.game.play(parse_edge(name, board).unwrap()).unwrap();
    }
    assert_eq!(app.game.owner(0), Some(Side::Cpu));
    assert_eq!(app.game.to_move, Side::Human);
    app.cursor = parse_edge("a3-b3", board).unwrap();
    assert!(app.human_can_act());
    app
}

#[test]
fn baseline_board_image_area() {
    assert_eq!(image_rect(BASELINE_WIDTH, BASELINE_HEIGHT, size(3, 3)), Rect::new(23, 7, 19, 10));
    assert_eq!(image_rect(BASELINE_WIDTH, BASELINE_HEIGHT, size(5, 5)), Rect::new(17, 4, 31, 16));
}

#[test]
fn board_is_an_image_with_text_labels_and_cursor_line() {
    for board in [size(2, 2), size(3, 3), size(5, 5), size(5, 2), size(2, 5)] {
        let (width, height) = required_terminal_size(board);
        for (width, height) in [(width, height), (width + 11, height + 3)] {
            for lang in [Lang::En, Lang::Ja] {
                let mut app = playing_app(board, lang);
                let rect = image_rect(width, height, board);
                let text = render_buffer_at(&app, width, height);
                assert!(text_board_cells(&text, rect) > 0, "{board:?} {lang:?}");
                assert_eq!(
                    text[(rect.x, rect.y)].symbol(),
                    "●",
                    "{board:?} {lang:?} the image starts at the first dot"
                );
                assert!(app.board_images.borrow().is_empty(), "image built without graphics");

                graphics_on(&mut app);
                let image = render_buffer_at(&app, width, height);
                assert_eq!(
                    text_board_cells(&image, rect),
                    0,
                    "{board:?} {lang:?}: text dots or edges under the board image"
                );
                // 行と列のラベル，下の案内の行，右の列は文字の描画と同じ．
                same_outside(&image, &text, rect).unwrap_or_else(|error| panic!("{board:?} {lang:?} {width}x{height}: {error}"));
                assert_eq!(
                    image[(rect.x, rect.y - 1)].symbol(),
                    "a",
                    "{board:?} {lang:?} column label above the first dot"
                );
                assert_eq!(image[(rect.x - 2, rect.y)].symbol(), "1", "{board:?} {lang:?} row label");
                let cursor_line = row_text(&image, rect.bottom());
                assert!(
                    cursor_line.contains(&format!("▸ {}", edge_name(board, app.cursor))),
                    "{board:?} {lang:?} cursor line: {cursor_line}"
                );
                assert_eq!(app.board_images.borrow().build_count(), 1);
                render_buffer_at(&app, width, height);
                assert_eq!(app.board_images.borrow().build_count(), 1, "the same board was rebuilt");

                // カーソルを動かすと作り直す．
                app.on_key(KeyEvent::from(KeyCode::Right));
                render_buffer_at(&app, width, height);
                assert_eq!(app.board_images.borrow().build_count(), 2);
            }
        }
    }
}

#[test]
fn baseline_screens_with_images_keep_the_text_outside_the_board() {
    for lang in [Lang::En, Lang::Ja] {
        for (name, mut app) in baseline_screens(lang) {
            if name == "title" {
                continue;
            }
            let text = render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            graphics_on(&mut app);
            let image = render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
            let rect = image_rect(BASELINE_WIDTH, BASELINE_HEIGHT, app.game.size);
            assert_eq!(text_board_cells(&image, rect), 0, "{lang:?} {name}");
            if app.screen == Screen::GameOver {
                // 結果の枠は縮図と帯を画像で置くので，枠の外だけを比べる（枠の中は `result_screen.rs`）．
                let result = result_area(Rect::new(0, 0, BASELINE_WIDTH, BASELINE_HEIGHT));
                same_outside_all(&image, &text, &[rect, result]).unwrap_or_else(|error| panic!("{lang:?} {name}: {error}"));
            } else {
                same_outside(&image, &text, rect).unwrap_or_else(|error| panic!("{lang:?} {name}: {error}"));
            }
            assert_eq!(app.board_images.borrow().build_count(), 1, "{lang:?} {name}");
        }
    }
}

#[test]
fn stroke_and_particles_stay_off_the_board_image() {
    let board = size(3, 3);
    let (width, height) = (BASELINE_WIDTH, BASELINE_HEIGHT);
    let mut app = playing_app(board, Lang::En);
    graphics_on(&mut app);
    let edge = parse_edge("c1-d1", board).unwrap();
    app.game.play(edge).unwrap();
    app.stroke = Some(Stroke {
        edge,
        by: Side::Human,
        closed: Vec::new(),
        started: Instant::now(),
    });
    let rect = image_rect(width, height, board);
    // 画像の領域の中と外に 1 つずつ紙吹雪を置く．
    for (x, y) in [(rect.x + 4, rect.y + 2), (1, rect.y + 2)] {
        app.particles.push(Particle {
            x: (f32::from(x) + 0.5) / f32::from(width),
            y: (f32::from(y) + 0.5) / f32::from(height),
            vx: 0.0,
            vy: 0.0,
            glyph: '*',
            color: (120, 200, 255),
        });
    }
    let buffer = render_buffer_at(&app, width, height);
    assert_eq!(text_board_cells(&buffer, rect), 0, "text drawn on the board image");
    assert_ne!(buffer[(rect.x + 4, rect.y + 2)].symbol(), "*", "particle drawn on the image");
    assert_eq!(buffer[(1, rect.y + 2)].symbol(), "*", "particle outside the image is missing");
    assert_eq!(app.board_images.borrow().build_count(), 1);

    // 伸びきったら（進みが変わったら）作り直し，引き終わった辺として描く．
    app.stroke.as_mut().unwrap().started = Instant::now() - Duration::from_secs(1);
    render_buffer_at(&app, width, height);
    assert_eq!(app.board_images.borrow().build_count(), 2);
}

#[test]
fn hint_does_not_flash_and_game_over_and_replay_are_images() {
    let board = size(3, 3);
    let mut app = playing_app(board, Lang::En);
    graphics_on(&mut app);
    app.hint = Hint::Edges {
        edges: vec![parse_edge("c1-d1", board).unwrap()],
        value: 1,
        exact: true,
    };
    for frame in [0, 4, 8, 12, 16] {
        app.frame = frame;
        render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
    }
    assert_eq!(app.board_images.borrow().build_count(), 1, "the hint must not flash in the image");

    for lang in [Lang::En, Lang::Ja] {
        let mut screens = baseline_screens(lang);
        let (_, mut replay) = screens.pop().unwrap();
        let (name, mut game_over) = screens.pop().unwrap();
        assert_eq!((name, game_over.screen), ("game_over", Screen::GameOver));
        let rect = image_rect(BASELINE_WIDTH, BASELINE_HEIGHT, game_over.game.size);
        let text = render_buffer_at(&game_over, BASELINE_WIDTH, BASELINE_HEIGHT);
        graphics_on(&mut game_over);
        for frame in [0, 4, 8, 12, 16] {
            game_over.frame = frame;
            let buffer = render_buffer_at(&game_over, BASELINE_WIDTH, BASELINE_HEIGHT);
            assert_eq!(text_board_cells(&buffer, rect), 0, "{lang:?}");
        }
        assert_eq!(
            game_over.board_images.borrow().build_count(),
            1,
            "game over rebuilt the board for a new frame"
        );
        // 結果の枠の外は文字の描画と同じ（結果の枠の中は縮図と帯の画像．`result_screen.rs` で確かめる）．
        game_over.frame = 0;
        let buffer = render_buffer_at(&game_over, BASELINE_WIDTH, BASELINE_HEIGHT);
        let result = result_area(Rect::new(0, 0, BASELINE_WIDTH, BASELINE_HEIGHT));
        same_outside_all(&buffer, &text, &[rect, result]).unwrap_or_else(|error| panic!("{lang:?}: {error}"));

        graphics_on(&mut replay);
        let rect = image_rect(BASELINE_WIDTH, BASELINE_HEIGHT, replay.game.size);
        let buffer = render_buffer_at(&replay, BASELINE_WIDTH, BASELINE_HEIGHT);
        assert_eq!(text_board_cells(&buffer, rect), 0, "{lang:?} replay");
        assert_eq!(replay.board_images.borrow().build_count(), 1);
    }
}

#[test]
fn title_logo_is_an_image_and_falls_back_to_text_without_graphics() {
    for lang in [Lang::En, Lang::Ja] {
        let mut app = App::new().with_lang(lang);
        let text = render_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        let logo_row = text.lines().position(|line| line.contains("DOTS AND BOXES")).expect("text logo");
        assert!(text.lines().nth(logo_row).unwrap().contains("●─────●"));
        let text_buffer = render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        graphics_on(&mut app);
        let buffer = render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        for row in logo_row..logo_row + 3 {
            let line = row_text(&buffer, row as u16);
            assert!(
                !line.contains("DOTS") && !line.contains('●') && !line.contains('│'),
                "{lang:?} text logo under the image: {line}"
            );
        }
        // ロゴの 3 行の外（`rs-dots-and-boxes` と副題を含む）は文字の描画と同じ．
        let logo = Rect::new(0, logo_row as u16, BASELINE_WIDTH, 3);
        same_outside(&buffer, &text_buffer, logo).unwrap_or_else(|error| panic!("{lang:?}: {error}"));
        assert!(text.lines().nth(logo_row + 3).unwrap().contains("rs-dots-and-boxes"), "{lang:?}");
        assert_eq!(app.title_images.borrow().build_count(), 1);
        app.frame = 18;
        render_buffer_at(&app, BASELINE_WIDTH, BASELINE_HEIGHT);
        assert_eq!(app.title_images.borrow().build_count(), 1, "the logo was rebuilt");
    }
}
