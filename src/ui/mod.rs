//! 盤可変の点と箱をターミナルへ描画する．
//!
//! 1 箱は 6 列 × 3 行（点の行 1 ＋ 箱の中 2 行．点・辺は 1 列）．盤は幅 `6C+1`・高さ `3R+1` で，これに
//! 左の行番号 3 列，上の列名 1 行，下の案内の行 1 行を足す（設計書 §5.1）．
//! 端末が画像を出せるときは，盤の点・辺・箱（[`board_image`]）とタイトルロゴ（[`title_image`]）を画像で描く．
//! 画像を使わないとき（`--graphics off`・テストの `TestBackend`）は文字で描く．

pub mod board_image;
pub mod title_image;

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Padding, Paragraph, Widget as _, Wrap},
};

use term_graphics::image_cache::{ImageRegions, place_image};

use crate::app::{Analysis, App, EdgeClass, Hint, Screen};
use crate::build_info;
use crate::chains::{self, Parity};
use crate::game::{BoardSize, DEFAULT_COLS, DEFAULT_ROWS, Edge, Outcome, Side, dot_column_name, edge_name};
use crate::i18n::{Lang, Msg};

type Rgb = (u8, u8, u8);

const BG: Rgb = (16, 16, 26);
const DIM: Rgb = (110, 110, 140);
const FAINT: Rgb = (70, 70, 96);
const TEXT: Rgb = (222, 222, 236);
const ACCENT: Rgb = (120, 200, 255);
const EDGE: Rgb = (150, 150, 170);
const BLUE: Rgb = (90, 160, 255);
const RED: Rgb = (255, 95, 110);
const BLUE_BOX: Rgb = (28, 52, 96);
const RED_BOX: Rgb = (92, 30, 42);
const LAST: Rgb = (250, 210, 70);
const TURN: Rgb = (200, 180, 110);
const GREEN: Rgb = (90, 220, 130);
const YELLOW: Rgb = (240, 200, 80);
const DANGER: Rgb = (255, 88, 110);
const PURPLE: Rgb = (165, 150, 255);
/// 画像の描画で選択中の辺を囲む枠の色．
const CURSOR: Rgb = (246, 246, 255);

/// 1 箱の幅（列）．
pub const BOX_WIDTH: u16 = 6;
/// 1 箱の高さ（行）．
pub const BOX_HEIGHT: u16 = 3;
const LABEL_WIDTH: u16 = 3;
const SIDE_WIDTH: u16 = 28;
const STATUS_HEIGHT: u16 = 8;
const SESSION_HEIGHT: u16 = 4;
const MIN_LOG_HEIGHT: u16 = 5;

/// 既定の 3×3 盤に必要な端末幅．
pub const MIN_WIDTH: u16 = required_terminal_size(BoardSize {
    cols: DEFAULT_COLS,
    rows: DEFAULT_ROWS,
})
.0;
/// 既定の 3×3 盤に必要な端末高．
pub const MIN_HEIGHT: u16 = required_terminal_size(BoardSize {
    cols: DEFAULT_COLS,
    rows: DEFAULT_ROWS,
})
.1;

/// About 画面は盤の大きさによらず 80×24 で読めるようにする．
pub const ABOUT_MIN_WIDTH: u16 = 80;
/// About 画面の最小端末高．
pub const ABOUT_MIN_HEIGHT: u16 = 24;

/// 盤の領域の大きさ（行番号・列名・案内の行を含む）．
pub const fn board_block_size(size: BoardSize) -> (u16, u16) {
    (LABEL_WIDTH + size.cols as u16 * BOX_WIDTH + 1, size.rows as u16 * BOX_HEIGHT + 3)
}

/// 盤面，右の列，操作案内が収まる最小端末サイズを返す．
pub const fn required_terminal_size(size: BoardSize) -> (u16, u16) {
    let (board_width, board_height) = board_block_size(size);
    let side_height = STATUS_HEIGHT + SESSION_HEIGHT + MIN_LOG_HEIGHT;
    let middle = max_u16(board_height, side_height);
    (max_u16(80, board_width + SIDE_WIDTH + 2), middle + 7)
}

const fn max_u16(left: u16, right: u16) -> u16 {
    if left > right { left } else { right }
}

fn color(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

fn fg(rgb: Rgb) -> Style {
    Style::new().fg(color(rgb))
}

fn shade(rgb: Rgb, delta: i16) -> Rgb {
    let shift = |component: u8| (i16::from(component) + delta).clamp(0, 255) as u8;
    (shift(rgb.0), shift(rgb.1), shift(rgb.2))
}

fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    (lerp(from.0, to.0), lerp(from.1, to.1), lerp(from.2, to.2))
}

fn side_color(side: Side) -> Rgb {
    match side {
        Side::Human => BLUE,
        Side::Cpu => RED,
    }
}

fn box_color(side: Side) -> Rgb {
    match side {
        Side::Human => BLUE_BOX,
        Side::Cpu => RED_BOX,
    }
}

/// 評価の欄の辺の色分けの色（文字・画像で共通）．
fn edge_class_color(class: EdgeClass) -> Rgb {
    match class {
        EdgeClass::Best => GREEN,
        EdgeClass::SameResult => YELLOW,
        EdgeClass::WorseResult => DANGER,
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(DIM))
        .title(Span::styled(title, fg(TEXT).add_modifier(Modifier::BOLD)))
}

fn key(label: &str) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::new().fg(color(BG)).bg(color(ACCENT)).add_modifier(Modifier::BOLD),
    )
}

/// 表示幅で右を空白で埋める（全角は 2 列）．
fn pad(text: &str, width: usize) -> String {
    let used = Line::raw(text).width();
    format!("{text}{}", " ".repeat(width.saturating_sub(used)))
}

/// 値（最終の得点差）の表記．推定には `?` を付ける．
pub fn format_value(value: i32, exact: bool) -> String {
    let mark = if exact { "" } else { "?" };
    if value == 0 { format!("0{mark}") } else { format!("{value:+}{mark}") }
}

/// 現在のアプリケーション状態を描画する．
pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(color(BG)).fg(color(TEXT))), area);
    let (required_width, required_height) = if app.screen == Screen::About {
        (ABOUT_MIN_WIDTH, ABOUT_MIN_HEIGHT)
    } else {
        required_terminal_size(app.game.size)
    };
    if area.width < required_width || area.height < required_height {
        let message = app.lang.resize(required_width, required_height, area.width, area.height);
        frame.render_widget(Paragraph::new(message).alignment(Alignment::Center), centered(area, area.width, 3));
        return;
    }

    let image_area = match app.screen {
        Screen::Title => draw_title(frame, app, area),
        Screen::About => {
            draw_about(frame, app, area);
            None
        }
        Screen::Playing | Screen::GameOver => draw_game(frame, app, area),
    };
    draw_particles(frame.buffer_mut(), app, area, &ImageRegions::from(image_area));
    if app.screen == Screen::GameOver {
        let (_, _, side, _) = game_layout(area);
        let (result, _) = game_over_side_layout(app, side);
        draw_result(frame, app, result);
    }
}

/// 画像を使えるか（画像方式が決まっていて，1 セルの画素数が分かっている）．
fn graphics_enabled(app: &App) -> bool {
    app.graphics.mode != crate::graphics::GraphicsMode::Off && app.graphics.cell_pixels.is_some()
}

/// タイトル画面を描く．ロゴを画像で描いたときはその領域を返す．
fn draw_title(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let [_, logo, subtitle, menu, footer, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(3),
        Constraint::Length(2),
        Constraint::Length(10),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(area);
    let edge = fg(EDGE);
    let logo_lines = vec![
        Line::from(vec![
            Span::styled("●─────●─────●", edge),
            Span::styled("   DOTS AND BOXES      ", fg(ACCENT).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("│", edge),
            Span::styled("  Y  ", Style::new().fg(color(BLUE)).bg(color(BLUE_BOX)).add_modifier(Modifier::BOLD)),
            Span::styled("│", edge),
            Span::styled("  C  ", Style::new().fg(color(RED)).bg(color(RED_BOX)).add_modifier(Modifier::BOLD)),
            Span::styled("│", edge),
            Span::styled("   DRAW · CLOSE · SCORE", fg(DIM).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![Span::styled("●─────●─────●", edge), Span::raw("                       ")]),
    ];
    let logo_image = draw_title_image(frame, app, logo);
    if logo_image.is_none() {
        frame.render_widget(Paragraph::new(logo_lines).alignment(Alignment::Center), logo);
    }
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("rs-dots-and-boxes", fg(TEXT).add_modifier(Modifier::BOLD)),
            Line::styled(Msg::TitleSubtitle.text(app.lang), fg(DIM)),
        ])
        .alignment(Alignment::Center),
        subtitle,
    );
    let row = |button: &str, label: &str, value: String| {
        Line::from(vec![
            Span::raw("  "),
            key(button),
            Span::styled(format!("  {} ", pad(label, 13)), fg(DIM)),
            Span::styled(value, fg(TEXT).add_modifier(Modifier::BOLD)),
        ])
    };
    let lines = vec![
        row("Enter", Msg::StartGame.text(app.lang), String::new()),
        row("d", Msg::Difficulty.text(app.lang), app.difficulty.label(app.lang).into()),
        row("f", Msg::First.text(app.lang), app.first.label(app.lang).into()),
        row(
            "z",
            Msg::BoardSize.text(app.lang),
            format!("{}×{}", app.game.size.cols, app.game.size.rows),
        ),
        row("l", Msg::Language.text(app.lang), app.lang.label().into()),
        Line::from(vec![
            Span::raw("  "),
            key("q"),
            Span::styled(format!("  {} ", pad(Msg::Quit.text(app.lang), 13)), fg(DIM)),
            key("a"),
            Span::styled(format!("  {}", Msg::About.text(app.lang)), fg(DIM)),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(panel(&format!(" {} ", Msg::Settings.text(app.lang))).padding(Padding::vertical(1))),
        centered(menu, 58, 10),
    );
    if (app.frame / 18).is_multiple_of(2) {
        frame.render_widget(
            Paragraph::new(Span::styled(Msg::StartPrompt.text(app.lang), fg(ACCENT).add_modifier(Modifier::BOLD))).alignment(Alignment::Center),
            footer,
        );
    }
    frame.render_widget(
        Paragraph::new(Span::styled(build_info::short_version(), fg(DIM))).alignment(Alignment::Right),
        Rect::new(area.x, area.bottom().saturating_sub(1), area.width.saturating_sub(1), 1),
    );
    logo_image
}

/// タイトルロゴを画像で置く．画像を使えないときやロゴの領域が足りないときは何もせず `None` を返す（文字のロゴで描く）．
fn draw_title_image(frame: &mut Frame, app: &App, logo: Rect) -> Option<Rect> {
    if !graphics_enabled(app) {
        return None;
    }
    let rect = title_image::logo_area(logo)?;
    let mut cache = app.title_images.borrow_mut();
    let protocol = cache.protocol(&app.graphics, rect.width, rect.height)?;
    Some(place_image(frame.buffer_mut(), protocol, rect))
}

/// About 画面に出す文言（見出しと本文）．
pub const ABOUT_LINES: [(Msg, bool); 17] = [
    (Msg::AboutRules, true),
    (Msg::AboutRuleDraw, false),
    (Msg::AboutRuleBox, false),
    (Msg::AboutEvaluation, true),
    (Msg::AboutEvalValue, false),
    (Msg::AboutEvalColors, false),
    (Msg::AboutEvalChains, false),
    (Msg::AboutEvalSolved, false),
    (Msg::AboutDifficulty, true),
    (Msg::AboutEasy, false),
    (Msg::AboutNormal, false),
    (Msg::AboutStrong, false),
    (Msg::AboutControls, true),
    (Msg::AboutControlPlay, false),
    (Msg::AboutControlGame, false),
    (Msg::AboutControlTitle, false),
    (Msg::AboutBack, true),
];

fn draw_about(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![
        Line::styled(Msg::AboutDescription.text(app.lang), fg(TEXT).add_modifier(Modifier::BOLD)),
        Line::raw(""),
    ];
    for (message, heading) in ABOUT_LINES.iter().take(ABOUT_LINES.len() - 1) {
        lines.push(if *heading {
            Line::styled(message.text(app.lang), fg(ACCENT).add_modifier(Modifier::BOLD))
        } else {
            Line::styled(format!("  {}", message.text(app.lang)), fg(TEXT))
        });
    }
    lines.extend([
        Line::raw(""),
        Line::from(vec![
            Span::styled(format!("{}: ", Msg::AboutVersion.text(app.lang)), fg(DIM)),
            Span::styled(build_info::short_version(), fg(TEXT)),
        ]),
        Line::from(vec![
            Span::styled(format!("{}: ", Msg::AboutRepository.text(app.lang)), fg(DIM)),
            Span::styled(env!("CARGO_PKG_REPOSITORY"), fg(TEXT)),
        ]),
    ]);
    let title = format!(" {} ", Msg::About.text(app.lang));
    let block = panel(&title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [content, footer] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), content);
    frame.render_widget(
        Paragraph::new(Span::styled(Msg::AboutBack.text(app.lang), fg(ACCENT))).alignment(Alignment::Center),
        footer,
    );
}

/// 対局画面を描く．盤を画像で描いたときはその領域を返す．
fn draw_game(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let (status, board, side, help) = game_layout(area);
    draw_status(frame, app, status);
    let board_image = draw_board(frame, app, board);
    if app.screen == Screen::GameOver {
        let (_, log) = game_over_side_layout(app, side);
        draw_move_log(frame, app, log);
    } else {
        draw_side(frame, app, side);
    }
    draw_help(frame, app, help);
    board_image
}

fn game_layout(area: Rect) -> (Rect, Rect, Rect, Rect) {
    let [status, middle, help] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1), Constraint::Length(4)]).areas(area);
    let [board, side] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(SIDE_WIDTH)]).areas(middle);
    (status, board, side, help)
}

fn game_over_side_layout(app: &App, area: Rect) -> (Rect, Rect) {
    let result_height = 5 + result_key_lines(app, area.width.saturating_sub(2)).len() as u16;
    let [result, log] = Layout::vertical([Constraint::Length(result_height), Constraint::Fill(1)]).areas(area);
    (result, log)
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![Span::styled(
        " DOTS AND BOXES ",
        Style::new().fg(color(BG)).bg(color(ACCENT)).add_modifier(Modifier::BOLD),
    )];
    if let Some(replay) = app.replay() {
        let state = if replay.position == replay.record.moves.len() {
            Msg::Finished.text(app.lang)
        } else if replay.paused {
            Msg::Paused.text(app.lang)
        } else {
            Msg::Playing.text(app.lang)
        };
        spans.extend([
            Span::styled(format!("  {state}"), fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(
                format!("  {}", app.lang.replay_progress(replay.position, replay.record.moves.len())),
                fg(TEXT),
            ),
            Span::styled(format!("  {} ", Msg::Speed.text(app.lang)), fg(DIM)),
            Span::styled(format!("{}ms", replay.interval.as_millis()), fg(TEXT)),
            Span::styled(format!("  {} ", Msg::Board.text(app.lang)), fg(DIM)),
            Span::styled(format!("{}×{}", app.game.size.cols, app.game.size.rows), fg(TEXT)),
        ]);
    } else {
        let side = app.game.to_move;
        let (headline, headline_color) = match app.game.outcome() {
            Some(Outcome::Win(winner)) => (app.message.clone(), side_color(winner)),
            Some(Outcome::Draw) => (app.message.clone(), PURPLE),
            None => (app.lang.turn(app.side_name(side), side.color_label(app.lang)), side_color(side)),
        };
        spans.extend([
            Span::styled(format!("  {headline}"), fg(headline_color).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {} ", Msg::Difficulty.text(app.lang)), fg(DIM)),
            Span::styled(app.difficulty.label(app.lang), fg(TEXT)),
            Span::styled(format!("  {} ", Msg::Board.text(app.lang)), fg(DIM)),
            Span::styled(format!("{}×{}", app.game.size.cols, app.game.size.rows), fg(TEXT)),
        ]);
    }
    frame.render_widget(Paragraph::new(Line::from(spans)).block(panel("")), area);
}

/// カーソルを盤に出すか（人の手番か，CPU が選んだ辺を見せているとき）．
fn cursor_visible(app: &App) -> bool {
    app.screen == Screen::Playing && (app.human_can_act() || app.cpu.as_ref().is_some_and(|turn| turn.showing))
}

/// 盤を描く．点・辺・箱を画像で描いたときはその領域を返す（行と列のラベル，下の案内の行は文字のまま）．
fn draw_board(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let size = app.game.size;
    let (width, height) = board_block_size(size);
    let content = centered(area, width, height);
    let ox = content.x + LABEL_WIDTH;
    let oy = content.y + 1;
    let buffer = frame.buffer_mut();

    for col in 0..=size.cols {
        buffer.set_string(ox + col as u16 * BOX_WIDTH, content.y, dot_column_name(col).to_string(), fg(DIM));
    }
    for row in 0..=size.rows {
        buffer.set_string(content.x, oy + row as u16 * BOX_HEIGHT, format!("{:>2}", row + 1), fg(DIM));
    }

    let image = draw_board_image(frame, app, area, ox, oy);
    if image.is_none() {
        draw_board_text(frame.buffer_mut(), app, ox, oy);
    }

    // 下の案内の行．
    let info = board_info(app);
    let info_y = oy + size.rows as u16 * BOX_HEIGHT + 1;
    let available = area.right().saturating_sub(content.x);
    Paragraph::new(Line::from(info)).render(Rect::new(content.x, info_y, available, 1), frame.buffer_mut());
    image
}

/// 点・辺・箱を画像で置く．画像を使えないときや盤の領域に収まらないときは何もせず `None` を返す（文字で描く）．
fn draw_board_image(frame: &mut Frame, app: &App, area: Rect, ox: u16, oy: u16) -> Option<Rect> {
    if !graphics_enabled(app) {
        return None;
    }
    let rect = board_image::image_rect(ox, oy, app.game.size);
    if rect.x < area.x || rect.right() > area.right() || rect.y < area.y || rect.bottom() > area.bottom() {
        return None;
    }
    let scene = board_image::BoardScene::from_app(app);
    let mut cache = app.board_images.borrow_mut();
    let protocol = cache.protocol(&app.graphics, &scene)?;
    Some(place_image(frame.buffer_mut(), protocol, rect))
}

/// 文字で点・辺・箱を描く．
fn draw_board_text(buffer: &mut Buffer, app: &App, ox: u16, oy: u16) {
    let size = app.game.size;

    // 閉じた箱．
    let stroke = app.stroke.as_ref();
    for row in 0..size.rows {
        for col in 0..size.cols {
            let index = size.box_index(row, col);
            let Some(owner) = app.game.owner(index) else {
                continue;
            };
            let fill = match stroke {
                Some(stroke) if stroke.closed.contains(&index) => stroke.fill_progress(),
                _ => 1.0,
            };
            if fill <= 0.0 {
                continue;
            }
            let background = mix(BG, box_color(owner), fill);
            let x = ox + col as u16 * BOX_WIDTH;
            let y = oy + row as u16 * BOX_HEIGHT;
            for dy in 1..BOX_HEIGHT {
                for dx in 1..BOX_WIDTH {
                    buffer[(x + dx, y + dy)].set_char(' ').set_bg(color(background));
                }
            }
            let mark = app.lang.box_mark(owner == Side::Human);
            let mark_width = Line::raw(mark).width() as u16;
            buffer.set_string(
                x + 1 + (BOX_WIDTH - 1 - mark_width) / 2,
                y + 1,
                mark,
                Style::new()
                    .fg(color(mix(BG, side_color(owner), fill)))
                    .bg(color(background))
                    .add_modifier(Modifier::BOLD),
            );
        }
    }

    // 辺．
    let last = app.game.last_edge();
    let turn_edges = app.game.last_turn_edges();
    let evaluation = if app.show_evaluation { app.evaluation() } else { None };
    let hint_edges = match &app.hint {
        Hint::Edges { edges, .. } => edges.as_slice(),
        _ => &[],
    };
    let hint_on = (app.frame / 8).is_multiple_of(2);
    let show_cursor = cursor_visible(app);
    for edge in 0..size.edges() {
        let (x, y, horizontal) = match size.edge(edge) {
            Edge::Horizontal { row, col } => (ox + col as u16 * BOX_WIDTH + 1, oy + row as u16 * BOX_HEIGHT, true),
            Edge::Vertical { row, col } => (ox + col as u16 * BOX_WIDTH, oy + row as u16 * BOX_HEIGHT + 1, false),
        };
        let cells: Vec<(u16, u16)> = if horizontal {
            (0..BOX_WIDTH - 1).map(|dx| (x + dx, y)).collect()
        } else {
            (0..BOX_HEIGHT - 1).map(|dy| (x, y + dy)).collect()
        };
        let glyph = if horizontal { '─' } else { '│' };
        if app.game.is_drawn(edge) {
            let progress = match stroke {
                Some(stroke) if stroke.edge == edge => stroke.edge_progress(),
                _ => 1.0,
            };
            let style = if Some(edge) == last {
                fg(LAST).add_modifier(Modifier::BOLD)
            } else if turn_edges.len() > 1 && turn_edges.contains(&edge) {
                fg(TURN)
            } else {
                fg(EDGE)
            };
            let shown = (progress * cells.len() as f32).ceil() as usize;
            for &(cx, cy) in cells.iter().take(shown.max(1)) {
                buffer[(cx, cy)].set_char(glyph).set_style(style);
            }
        } else {
            let style = if hint_edges.contains(&edge) {
                if hint_on { fg(GREEN).add_modifier(Modifier::BOLD) } else { fg(FAINT) }
            } else {
                match evaluation.and_then(|evaluation| evaluation.class(edge)) {
                    Some(class) => fg(edge_class_color(class)).add_modifier(Modifier::BOLD),
                    None => fg(FAINT),
                }
            };
            let (cx, cy) = if horizontal { cells[cells.len() / 2] } else { cells[0] };
            buffer[(cx, cy)].set_char('·').set_style(style);
        }
        if show_cursor && edge == app.cursor {
            for &(cx, cy) in &cells {
                let cell = &mut buffer[(cx, cy)];
                cell.set_style(cell.style().add_modifier(Modifier::REVERSED));
            }
        }
    }

    // 点．
    for row in 0..=size.rows {
        for col in 0..=size.cols {
            buffer[(ox + col as u16 * BOX_WIDTH, oy + row as u16 * BOX_HEIGHT)]
                .set_char('●')
                .set_style(fg(TEXT));
        }
    }
}

/// 盤の下の案内: ヒントの状態，またはカーソルのある辺（評価の欄を開いていればその値）．
fn board_info(app: &App) -> Vec<Span<'static>> {
    match &app.hint {
        Hint::Thinking => return vec![Span::styled(Msg::HintThinking.text(app.lang), fg(DIM))],
        Hint::Edges { value, exact, .. } => {
            return vec![
                Span::styled(Msg::HintBest.text(app.lang), fg(GREEN)),
                Span::styled(format!("  {}", format_value(*value, *exact)), fg(GREEN).add_modifier(Modifier::BOLD)),
            ];
        }
        Hint::None => {}
    }
    if !cursor_visible(app) {
        return Vec::new();
    }
    let mut spans = vec![Span::styled(
        format!("▸ {}", edge_name(app.game.size, app.cursor)),
        fg(ACCENT).add_modifier(Modifier::BOLD),
    )];
    if app.game.is_drawn(app.cursor) {
        spans.push(Span::styled(format!("  {}", Msg::AlreadyDrawn.text(app.lang)), fg(DIM)));
    } else if app.show_evaluation {
        spans.push(Span::styled(format!("  {}", cursor_value_text(app)), fg(TEXT)));
    }
    spans
}

/// カーソルのある辺の値．
fn cursor_value_text(app: &App) -> String {
    match &app.analysis {
        Analysis::Ready(evaluation) => evaluation
            .values
            .get(app.cursor)
            .copied()
            .flatten()
            .map_or_else(|| "?".into(), |value| format_value(value, evaluation.exact[app.cursor])),
        Analysis::Idle | Analysis::WaitingForTable { .. } | Analysis::Thinking { .. } => Msg::Analyzing.text(app.lang).into(),
    }
}

fn draw_side(frame: &mut Frame, app: &App, area: Rect) {
    let (info, stats, log) = if app.replay().is_some() {
        let [info, log] = Layout::vertical([Constraint::Length(STATUS_HEIGHT), Constraint::Fill(1)]).areas(area);
        (info, None, log)
    } else {
        let [info, stats, log] =
            Layout::vertical([Constraint::Length(STATUS_HEIGHT), Constraint::Length(SESSION_HEIGHT), Constraint::Fill(1)]).areas(area);
        (info, Some(stats), log)
    };

    let human = app.side_name(Side::Human);
    let cpu = app.side_name(Side::Cpu);
    let mut lines = vec![Line::from(vec![
        Span::styled(format!(" {human} "), fg(DIM)),
        Span::styled(Side::Human.color_label(app.lang), fg(BLUE).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  {cpu} "), fg(DIM)),
        Span::styled(Side::Cpu.color_label(app.lang), fg(RED).add_modifier(Modifier::BOLD)),
    ])];
    if app.replay().is_none() {
        lines.push(Line::from(vec![
            Span::styled(format!(" {} ", Msg::Difficulty.text(app.lang)), fg(DIM)),
            Span::styled(app.difficulty.label(app.lang), fg(TEXT)),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled(format!(" {} ", Msg::Score.text(app.lang)), fg(DIM)),
        Span::styled(
            app.lang.score(human, app.game.score(Side::Human), cpu, app.game.score(Side::Cpu)),
            fg(TEXT).add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::styled(
        format!(" {}", app.lang.remaining_boxes(app.game.remaining_boxes())),
        fg(TEXT),
    ));
    lines.push(Line::styled(format!(" {}", app.message), fg(ACCENT)));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(&format!(" {} ", Msg::Status.text(app.lang)))),
        info,
    );

    if let Some(stats) = stats {
        let stats_line = app.lang.stats(app.stats.wins, app.stats.losses, app.stats.draws);
        frame.render_widget(
            Paragraph::new(vec![Line::styled(stats_line, fg(TEXT).add_modifier(Modifier::BOLD))])
                .block(panel(&format!(" {} ", Msg::SessionScore.text(app.lang)))),
            stats,
        );
    }

    if app.show_evaluation {
        draw_evaluation(frame, app, log);
    } else {
        draw_move_log(frame, app, log);
    }
}

fn draw_move_log(frame: &mut Frame, app: &App, area: Rect) {
    let rows = area.height.saturating_sub(2) as usize;
    let history = &app.game.history;
    let start = history.len().saturating_sub(rows);
    let lines = history[start..]
        .iter()
        .enumerate()
        .map(|(offset, step)| {
            let mut spans = vec![
                Span::styled(format!(" {:>2}. ", start + offset + 1), fg(DIM)),
                Span::styled(format!("{} ", app.side_name(step.side)), fg(side_color(step.side))),
                Span::styled(edge_name(app.game.size, step.edge), fg(TEXT)),
            ];
            if step.closed > 0 {
                spans.push(Span::styled(
                    format!(" +{}", step.closed),
                    fg(side_color(step.side)).add_modifier(Modifier::BOLD),
                ));
            }
            Line::from(spans)
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines).block(panel(&format!(" {} ", Msg::MoveLog.text(app.lang)))), area);
}

/// 評価の欄: カーソルの辺と最善の辺の値，鎖とループ，長い鎖の規則のパリティ（目安）．
fn draw_evaluation(frame: &mut Frame, app: &App, area: Rect) {
    let lang = app.lang;
    let mut lines = Vec::new();
    match &app.analysis {
        Analysis::Ready(evaluation) => {
            let cursor = if app.game.is_drawn(app.cursor) {
                Msg::AlreadyDrawn.text(lang).to_string()
            } else {
                evaluation
                    .values
                    .get(app.cursor)
                    .copied()
                    .flatten()
                    .map_or_else(|| "?".into(), |value| format_value(value, evaluation.exact[app.cursor]))
            };
            lines.push(Line::from(vec![
                Span::styled(format!(" {} ", Msg::Cursor.text(lang)), fg(DIM)),
                Span::styled(format!("{} ", edge_name(app.game.size, app.cursor)), fg(ACCENT)),
                Span::styled(cursor, fg(TEXT).add_modifier(Modifier::BOLD)),
            ]));
            let best = evaluation.best_edges();
            if let (Some(&edge), Some(value)) = (best.first(), evaluation.best_value()) {
                let more = if best.len() > 1 {
                    match lang {
                        Lang::En => format!(" +{} tied", best.len() - 1),
                        Lang::Ja => format!(" ほか同値{}", best.len() - 1),
                    }
                } else {
                    String::new()
                };
                lines.push(Line::from(vec![
                    Span::styled(format!(" {} ", Msg::Best.text(lang)), fg(DIM)),
                    Span::styled(format!("{} ", edge_name(app.game.size, edge)), fg(GREEN)),
                    Span::styled(format_value(value, evaluation.exact[edge]), fg(GREEN).add_modifier(Modifier::BOLD)),
                    Span::styled(more, fg(DIM)),
                ]));
            }
        }
        Analysis::Idle | Analysis::WaitingForTable { .. } | Analysis::Thinking { .. } => {
            lines.push(Line::styled(format!(" {}", Msg::Analyzing.text(lang)), fg(DIM)));
        }
    }

    let summary = chains::analyze(&app.game.geometry, app.game.drawn());
    let list = |lengths: &[usize]| {
        if lengths.is_empty() {
            Msg::NoChains.text(lang).to_string()
        } else {
            lengths.iter().map(usize::to_string).collect::<Vec<_>>().join(",")
        }
    };
    let mut chain_spans = vec![
        Span::styled(format!(" {} ", Msg::Chains.text(lang)), fg(DIM)),
        Span::styled(list(&summary.chains), fg(TEXT)),
        Span::styled(format!(" {} ", Msg::Loops.text(lang)), fg(DIM)),
        Span::styled(list(&summary.loops), fg(TEXT)),
    ];
    if summary.capturable > 0 {
        chain_spans.push(Span::styled(format!(" {} ", Msg::Capturable.text(lang)), fg(DIM)));
        chain_spans.push(Span::styled(summary.capturable.to_string(), fg(YELLOW).add_modifier(Modifier::BOLD)));
    }
    lines.push(Line::from(chain_spans));
    let parity = Parity::new(app.game.size, summary.long_chains());
    lines.push(Line::styled(
        format!(" {}", lang.parity_line(parity.dots, parity.long_chains, parity.total, parity.is_even())),
        fg(TEXT),
    ));
    let favoured = if parity.favours_first() {
        app.game.first
    } else {
        app.game.first.other()
    };
    lines.push(Line::styled(
        format!(" {}", lang.parity_guide(app.side_name(favoured), parity.favours_first())),
        fg(side_color(favoured)),
    ));
    frame.render_widget(Paragraph::new(lines).block(panel(&format!(" {} ", Msg::Evaluation.text(lang)))), area);
}

fn draw_help(frame: &mut Frame, app: &App, area: Rect) {
    let (items, split): (Vec<(&str, &str)>, usize) = if app.replay().is_some() {
        (
            vec![
                ("Space", Msg::PlayPause.text(app.lang)),
                ("←→", Msg::PreviousNext.text(app.lang)),
                ("g/G", Msg::BeginningEnd.text(app.lang)),
                ("+/-", Msg::Speed.text(app.lang)),
                ("e", Msg::Evaluation.text(app.lang)),
                ("t", Msg::Title.text(app.lang)),
                ("q", Msg::End.text(app.lang)),
            ],
            4,
        )
    } else if app.screen == Screen::GameOver {
        (
            vec![
                ("Enter", Msg::NewGame.text(app.lang)),
                ("s", Msg::Save.text(app.lang)),
                ("t", Msg::Title.text(app.lang)),
                ("q", Msg::End.text(app.lang)),
            ],
            4,
        )
    } else {
        (
            vec![
                (Msg::ArrowKeys.text(app.lang), Msg::EdgeSelect.text(app.lang)),
                ("Tab", Msg::Orientation.text(app.lang)),
                ("Enter", Msg::DrawEdge.text(app.lang)),
                ("h", Msg::Hint.text(app.lang)),
                ("e", Msg::Evaluation.text(app.lang)),
                ("s", Msg::Save.text(app.lang)),
                ("n", Msg::New.text(app.lang)),
                ("t", Msg::Title.text(app.lang)),
                ("q", Msg::End.text(app.lang)),
            ],
            4,
        )
    };
    let help_line = |row: &[(&str, &str)]| {
        let mut spans = Vec::new();
        for (button, description) in row {
            spans.push(key(button));
            spans.push(Span::styled(format!(" {description} "), fg(DIM)));
        }
        Line::from(spans)
    };
    let mut lines = vec![help_line(&items[..split])];
    if split < items.len() {
        lines.push(help_line(&items[split..]));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel("")), area);
}

/// 紙吹雪などを描く．画像を置いた領域（`images`）には書かない．
fn draw_particles(buffer: &mut Buffer, app: &App, area: Rect, images: &ImageRegions) {
    for particle in &app.particles {
        if !(0.0..1.0).contains(&particle.x) || !(0.0..1.0).contains(&particle.y) {
            continue;
        }
        let x = area.x + (particle.x * f32::from(area.width)) as u16;
        let y = area.y + (particle.y * f32::from(area.height)) as u16;
        if x < area.right() && y < area.bottom() && !images.covers(ratatui::layout::Position::new(x, y)) && buffer[(x, y)].symbol() == " " {
            buffer[(x, y)].set_char(particle.glyph).set_fg(color(particle.color));
        }
    }
}

fn result_key_lines(app: &App, available_width: u16) -> Vec<Line<'static>> {
    let ((first_key, first_label), (second_key, second_label)) = if app.replay().is_some() {
        (("←", Msg::BackOne.text(app.lang)), ("t", Msg::Title.text(app.lang)))
    } else {
        (("Enter", Msg::NewGame.text(app.lang)), ("t", Msg::Title.text(app.lang)))
    };
    let combined = Line::from(vec![
        key(first_key),
        Span::styled(format!(" {first_label} "), fg(DIM)),
        key(second_key),
        Span::styled(format!(" {second_label}"), fg(DIM)),
    ]);
    if combined.width() <= usize::from(available_width) {
        vec![combined]
    } else {
        vec![
            Line::from(vec![key(first_key), Span::styled(format!(" {first_label}"), fg(DIM))]),
            Line::from(vec![key(second_key), Span::styled(format!(" {second_label}"), fg(DIM))]),
        ]
    }
}

fn draw_result(frame: &mut Frame, app: &App, area: Rect) {
    let result_color = match app.game.outcome() {
        Some(Outcome::Win(side)) => side_color(side),
        Some(Outcome::Draw) => PURPLE,
        None => ACCENT,
    };
    let pulse = if (app.frame / 8).is_multiple_of(2) {
        result_color
    } else {
        shade(result_color, -70)
    };
    let human = app.side_name(Side::Human);
    let cpu = app.side_name(Side::Cpu);
    let mut lines = vec![
        Line::styled(app.message.clone(), fg(result_color).add_modifier(Modifier::BOLD)),
        Line::styled(
            app.lang.score(human, app.game.score(Side::Human), cpu, app.game.score(Side::Cpu)),
            fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!(
                "{}  {}",
                app.lang.moves_count(app.game.history.len()),
                app.lang.board_card(app.game.size.cols, app.game.size.rows)
            ),
            fg(DIM),
        ),
    ];
    lines.extend(result_key_lines(app, area.width.saturating_sub(2)));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center).block(
            Block::bordered()
                .border_type(BorderType::Double)
                .border_style(fg(pulse))
                .style(Style::new().bg(color(BG))),
        ),
        area,
    );
}
