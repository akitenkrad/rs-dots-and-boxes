//! 文字の描画: 全ての盤の大きさ・両方の言語で画面が収まること，盤の記号の位置，カーソル移動の規則．

use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;
use ratatui::text::Line;
use rs_dots_and_boxes::app::{Analysis, App, Direction, EdgeEvaluation, Hint, Particle, Screen, Stroke, move_cursor, row_end, toggle_orientation};
use rs_dots_and_boxes::game::{BoardSize, Side, edge_name, parse_edge};
use rs_dots_and_boxes::i18n::{Lang, Msg};
use rs_dots_and_boxes::ui::{MIN_HEIGHT, MIN_WIDTH, board_block_size, draw, format_value, required_terminal_size};

pub(crate) fn render(app: &App) -> String {
    let (width, height) = required_terminal_size(app.game.size);
    render_at(app, width, height)
}

pub(crate) fn render_at(app: &App, width: u16, height: u16) -> String {
    let buffer = render_buffer_at(app, width, height);
    let mut output = String::new();
    for y in 0..height {
        let mut skip = 0;
        for x in 0..width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let symbol = buffer[(x, y)].symbol();
            output.push_str(symbol);
            skip = symbol
                .chars()
                .map(|character| if !character.is_ascii() && character as u32 > 0x2fff { 2 } else { 1 })
                .sum::<usize>()
                .saturating_sub(1);
        }
        output.push('\n');
    }
    for line in output.lines() {
        assert!(Line::raw(line).width() <= usize::from(width), "line exceeds {width} columns: {line:?}");
    }
    output
}

pub(crate) fn render_buffer_at(app: &App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn edge(board: BoardSize, name: &str) -> usize {
    parse_edge(name, board).unwrap_or_else(|| panic!("{name}"))
}

const SIZES: [(usize, usize); 6] = [(2, 2), (3, 2), (3, 3), (4, 4), (5, 2), (5, 5)];

#[test]
fn required_sizes_fit_the_ui_baseline_for_every_board() {
    assert_eq!(required_terminal_size(BoardSize::default()), (MIN_WIDTH, MIN_HEIGHT));
    assert_eq!((MIN_WIDTH, MIN_HEIGHT), (80, 24));
    for cols in 2..=5 {
        for rows in 2..=5 {
            let (width, height) = required_terminal_size(size(cols, rows));
            assert!(width <= 90 && height <= 26, "{cols}x{rows}: {width}x{height}");
        }
    }
    // 5×5 の盤の領域は 34×18（設計書 §5.1）．
    assert_eq!(board_block_size(size(5, 5)), (34, 18));
    assert_eq!(required_terminal_size(size(5, 5)), (80, 25));
}

#[test]
fn every_board_renders_title_play_evaluation_game_over_and_replay_in_both_languages() {
    for (cols, rows) in SIZES {
        let board = size(cols, rows);
        for lang in [Lang::En, Lang::Ja] {
            let mut app = App::with_size(board).with_lang(lang);
            let title = render(&app);
            assert!(title.contains("rs-dots-and-boxes"), "{board:?}\n{title}");
            assert!(title.contains(Msg::BoardSize.text(lang)), "{title}");
            assert!(title.contains(&format!("{cols}×{rows}")), "{title}");

            app.start();
            let first = app.cursor;
            app.game.play(first).unwrap();
            app.stroke = Some(Stroke {
                edge: first,
                by: Side::Human,
                closed: Vec::new(),
                started: Instant::now(),
            });
            app.particles.push(Particle {
                x: 0.5,
                y: 0.5,
                vx: 0.0,
                vy: 0.0,
                glyph: '*',
                color: (120, 200, 255),
            });
            let playing = render(&app);
            assert!(playing.contains(Msg::MoveLog.text(lang)), "{board:?}\n{playing}");
            assert!(playing.contains(Msg::SessionScore.text(lang)), "{playing}");
            assert!(playing.contains(&edge_name(board, first)), "{playing}");

            app.stroke = None;
            app.show_evaluation = true;
            app.analysis = Analysis::Thinking { job_id: 1, for_hint: false };
            let thinking = render(&app);
            assert!(thinking.contains(Msg::Analyzing.text(lang)), "{thinking}");
            assert!(thinking.contains(Msg::Chains.text(lang)), "{thinking}");

            let mut game_over = App::with_size(board).with_lang(lang);
            game_over.start();
            for edge in 0..board.edges() {
                game_over.game.play(edge).unwrap();
            }
            game_over.screen = Screen::GameOver;
            game_over.message = Msg::Draw.text(lang).into();
            let screen = render(&game_over);
            assert!(screen.contains(&lang.board_card(cols, rows)), "{screen}");
        }
    }
}

#[test]
fn board_symbols_are_where_the_layout_says() {
    let board = size(3, 3);
    let mut app = App::with_size(board);
    app.start();
    for name in ["a1-b1", "a1-a2", "b1-b2", "a2-b2", "c3-d3"] {
        app.game.play(edge(board, name)).unwrap();
    }
    // あなた a1-b1 → CPU a1-a2 → あなた b1-b2 → CPU a2-b2（左上の箱を閉じる）→ CPU c3-d3．
    assert_eq!(app.game.score(Side::Cpu), 1);
    app.cursor = edge(board, "b2-c2");
    let (width, height) = required_terminal_size(board);
    let buffer = render_buffer_at(&app, width, height);
    // 盤の領域は 22×12 で，左の盤の領域（幅 width − 28）の中央に置く．
    let (block_width, block_height) = board_block_size(board);
    let board_area_width = width - 28;
    let board_area_height = height - 7;
    let x0 = (board_area_width - block_width) / 2;
    let y0 = 3 + (board_area_height - block_height) / 2;
    let ox = x0 + 3;
    let oy = y0 + 1;
    // 列名と行番号．
    assert_eq!(buffer[(ox, y0)].symbol(), "a");
    assert_eq!(buffer[(ox + 18, y0)].symbol(), "d");
    assert_eq!(buffer[(x0 + 1, oy)].symbol(), "1");
    // 点．
    for (dx, dy) in [(0, 0), (6, 0), (18, 9)] {
        assert_eq!(buffer[(ox + dx, oy + dy)].symbol(), "●", "{dx},{dy}");
    }
    // 引いた横の辺と縦の辺．
    for dx in 1..6 {
        assert_eq!(buffer[(ox + dx, oy)].symbol(), "─");
    }
    assert_eq!(buffer[(ox, oy + 1)].symbol(), "│");
    assert_eq!(buffer[(ox, oy + 2)].symbol(), "│");
    // 閉じた箱の印（CPU は C）．
    assert_eq!(buffer[(ox + 3, oy + 1)].symbol(), "C");
    // 引いていない辺は中央の «·»．
    assert_eq!(buffer[(ox + 9, oy)].symbol(), "·");
    // カーソルの辺（b2-c2）は反転表示．
    for dx in 7..12 {
        assert!(buffer[(ox + dx, oy + 3)].modifier.contains(Modifier::REVERSED), "{dx}");
    }
    // 直前の手の辺（c3-d3）は太字，同じ手番で先に引いた辺（a2-b2）は太字にしない．
    assert_eq!(app.game.to_move, Side::Human);
    assert!(buffer[(ox + 13, oy + 6)].modifier.contains(Modifier::BOLD));
    assert!(!buffer[(ox + 1, oy + 3)].modifier.contains(Modifier::BOLD));
}

#[test]
fn evaluation_panel_shows_values_chains_and_parity() {
    let board = size(3, 3);
    let mut app = App::with_size(board).with_lang(Lang::En);
    app.start();
    for name in ["a1-b1", "a2-b2"] {
        app.game.play(edge(board, name)).unwrap();
    }
    app.show_evaluation = true;
    app.cursor = edge(board, "a1-a2");
    let mut values = vec![None; board.edges()];
    let mut exact = vec![false; board.edges()];
    for (index, value) in values.iter_mut().enumerate() {
        if !app.game.is_drawn(index) {
            *value = Some(-1);
            exact[index] = true;
        }
    }
    values[edge(board, "c3-d3")] = Some(3);
    app.analysis = Analysis::Ready(EdgeEvaluation {
        mover: app.game.to_move,
        values,
        exact,
    });
    let screen = render_at(&app, 90, 26);
    assert!(screen.contains("Cursor a1-a2 -1"), "{screen}");
    assert!(screen.contains("Best c3-d3 +3"), "{screen}");
    assert!(screen.contains("Dots+long: 16+0=16 even"), "{screen}");
    assert!(screen.contains("guide: first (You)"), "{screen}");
    assert!(screen.contains("▸ a1-a2  -1"), "{screen}");
}

#[test]
fn values_are_signed_and_estimates_marked() {
    assert_eq!(format_value(3, true), "+3");
    assert_eq!(format_value(-1, true), "-1");
    assert_eq!(format_value(0, true), "0");
    assert_eq!(format_value(2, false), "+2?");
}

#[test]
fn hint_flashes_best_edges_and_reports_the_value() {
    let board = size(2, 2);
    let mut app = App::with_size(board).with_lang(Lang::Ja);
    app.start();
    app.hint = Hint::Edges {
        edges: vec![0],
        value: 2,
        exact: true,
    };
    let screen = render(&app);
    assert!(screen.contains(Msg::HintBest.text(Lang::Ja)), "{screen}");
    assert!(screen.contains("+2"), "{screen}");
}

#[test]
fn small_terminal_asks_to_resize() {
    let app = App::with_size(size(5, 5));
    let screen = render_at(&app, 79, 25);
    assert!(screen.contains("at least 80x25"), "{screen}");
}

/// カーソル移動の規則（設計書 §5.3）の表．
#[test]
fn cursor_moves_to_the_nearest_edge_in_the_arrow_direction() {
    let board = size(3, 3);
    let cases = [
        // 横の辺から ↓ で すぐ下の左の縦の辺，もう一度 ↓ でその下の横の辺（1 段下の同じ列）．
        ("b1-c1", Direction::Down, "b1-b2"),
        ("b1-b2", Direction::Down, "b2-c2"),
        ("b2-c2", Direction::Up, "b1-b2"),
        ("b1-b2", Direction::Up, "b1-c1"),
        // 縦の辺から → で すぐ右の上の横の辺，もう一度 → でその右の縦の辺（同じ行）．
        ("b1-b2", Direction::Right, "b1-c1"),
        ("b1-c1", Direction::Right, "c1-c2"),
        ("c1-c2", Direction::Left, "b1-c1"),
        ("b1-c1", Direction::Left, "b1-b2"),
        // 横の辺から → は 1 段下の縦の辺ではなく同じ行の次の横の辺より近い縦の辺（右下）．
        ("a2-b2", Direction::Right, "b2-b3"),
        // 盤の端では動かない．
        ("a1-b1", Direction::Up, "a1-b1"),
        ("a1-a2", Direction::Left, "a1-a2"),
        ("c4-d4", Direction::Down, "c4-d4"),
        ("d3-d4", Direction::Right, "d3-d4"),
    ];
    for (from, direction, to) in cases {
        let moved = move_cursor(board, edge(board, from), direction);
        assert_eq!(edge_name(board, moved), to, "{from} {direction:?}");
    }
    // 4 方向を繰り返せば全ての辺に届く．
    let mut reached = std::collections::HashSet::new();
    let mut frontier = vec![edge(board, "b2-c2")];
    while let Some(current) = frontier.pop() {
        if !reached.insert(current) {
            continue;
        }
        for direction in [Direction::Up, Direction::Down, Direction::Left, Direction::Right] {
            frontier.push(move_cursor(board, current, direction));
        }
    }
    assert_eq!(reached.len(), board.edges());
}

#[test]
fn tab_home_and_end_move_within_the_row() {
    let board = size(3, 3);
    let cases = [("b2-c2", "c2-c3"), ("c2-c3", "c2-d2"), ("a4-b4", "b3-b4"), ("d1-d2", "c1-d1")];
    for (from, to) in cases {
        assert_eq!(edge_name(board, toggle_orientation(board, edge(board, from))), to, "{from}");
    }
    assert_eq!(edge_name(board, row_end(board, edge(board, "b2-c2"), false)), "a2-b2");
    assert_eq!(edge_name(board, row_end(board, edge(board, "b2-c2"), true)), "c2-d2");
    assert_eq!(edge_name(board, row_end(board, edge(board, "b2-b3"), false)), "a2-a3");
    assert_eq!(edge_name(board, row_end(board, edge(board, "b2-b3"), true)), "d2-d3");
}

#[test]
fn stroke_animation_grows_the_edge() {
    let board = size(3, 3);
    let mut app = App::with_size(board);
    app.start();
    let first = edge(board, "a1-b1");
    app.game.play(first).unwrap();
    app.stroke = Some(Stroke {
        edge: first,
        by: Side::Human,
        closed: Vec::new(),
        started: Instant::now() - Duration::from_millis(80),
    });
    let partial = render(&app);
    app.stroke = None;
    let full = render(&app);
    assert!(partial.matches('─').count() < full.matches('─').count(), "{partial}\n{full}");
}

#[test]
#[ignore = "prints screens"]
fn dump_screens() {
    for (cols, rows) in [(3, 3), (5, 5)] {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = App::with_size(size(cols, rows)).with_lang(lang);
            println!("{}", render_at(&app, 90, 26));
            app.start();
            for name in ["a1-b1", "a1-a2", "b1-b2", "a2-b2", "b2-c2"] {
                app.game.play(edge(app.game.size, name)).unwrap();
            }
            println!("{}", render_at(&app, 90, 26));
        }
    }
}
