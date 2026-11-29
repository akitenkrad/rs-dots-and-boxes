//! 盤（点・辺・箱）を 1 枚の画像に描き，端末の画像プロトコルで置く．
//!
//! 画像の領域は文字の描画（`draw_board`）の «点・辺・箱» の領域にぴったり合わせる: 左上の点のセルから
//! 横 `6C+1` セル × 縦 `3R+1` セル．点の中心は文字の描画で `●` を書くセルの中心に来る（列名の真下，行番号の右）．
//! 行と列のラベル，下の案内の行（`▸ b2-c2 -5`）は文字のまま．
//!
//! 背景・未着手の辺の点線・点（丸）は «盤の大きさ＋1 セルの画素数» ごとに 1 回だけ描いて持っておき，
//! その上に箱・辺・印を重ねる．辺は点の縁から縁まで（点に重ならない）なので，点を描き直さなくてよい．
//! 引かれた辺は中立の灰色（`EDGE`），直前の手は黄色（`LAST`）で太く，同じ手番の他の辺は薄い黄色（`TURN`）．
//! 閉じた箱は取った側の色（あなた青・CPU 赤）の角丸の塗り．選択中の辺は白い枠，ヒントは緑の実線，
//! 評価の表示中は未着手の辺を評価の 3 色の破線と，辺の脇の小さな数字（最終の得点差）で示す．
//! ヒントは文字の描画のような明滅はさせない（画像を送り直さないため）．
//! アニメーション（辺が伸びる 200 ms・箱が塗られる 250 ms）は進みを量子化してキャッシュ鍵に入れる．
//! [`BoardImageCache`] は «盤の状態・大きさ・カーソル・直前の手番の辺・ヒント・評価の色（表示中のみ）・
//! アニメーションの進み（量子化）・1 セルの画素数» を鍵に，同じ鍵の画像と protocol を作り直さずに使い回す．

use ratatui::layout::{Rect, Size};
use ratatui_image::protocol::Protocol;
use term_graphics::image_cache::ImageCache;
use term_graphics::strokes::{GLYPH_ASPECT, GLYPH_GAP, TextStyle, draw_glyph, glyph};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use super::{BG, BOX_HEIGHT, BOX_WIDTH, CURSOR, EDGE, FAINT, GREEN, LAST, Rgb, TEXT, TURN, box_color, edge_class_color, mix, side_color};
use crate::app::{App, Hint};
use crate::game::{BoardSize, Edge, Side};
use crate::graphics::{CellPixels, GraphicsDetection};

/// 辺が伸びる進みを何段に量子化するか（0 が引き始め，この値が引き終わり）．
pub const EDGE_STEPS: u8 = 8;
/// 箱が塗られる進みを何段に量子化するか．
pub const FILL_STEPS: u8 = 8;
/// キャッシュに持つ画像の数の上限（アニメーション 1 回分の段と，カーソルの移動が数回分収まる数）．
const CACHE_LIMIT: usize = 32;
/// 塗り始めの箱の大きさ（塗り終わりに対する比）．
const FILL_START_SCALE: f32 = 0.35;

/// 盤の画像の大きさ（セル）．幅 `6C+1`，高さ `3R+1`．
pub const fn board_cells(size: BoardSize) -> (u16, u16) {
    (size.cols as u16 * BOX_WIDTH + 1, size.rows as u16 * BOX_HEIGHT + 1)
}

/// 画像の大きさ（画素）．
pub fn board_pixel_size(cell_pixels: CellPixels, size: BoardSize) -> (u32, u32) {
    let (columns, rows) = board_cells(size);
    (
        u32::from(columns) * u32::from(cell_pixels.width),
        u32::from(rows) * u32::from(cell_pixels.height),
    )
}

/// 左上の点のセル（`ox`・`oy`）から，画像を置く領域を返す．
pub fn image_rect(ox: u16, oy: u16, size: BoardSize) -> Rect {
    let (columns, rows) = board_cells(size);
    Rect::new(ox, oy, columns, rows)
}

/// 辺が伸びる進み（0〜1）を量子化する．
pub fn edge_step(progress: f32) -> u8 {
    (progress.clamp(0.0, 1.0) * f32::from(EDGE_STEPS)).round() as u8
}

/// 箱が塗られる進み（0〜1）を量子化する．
pub fn fill_step(progress: f32) -> u8 {
    (progress.clamp(0.0, 1.0) * f32::from(FILL_STEPS)).round() as u8
}

/// 引いている途中の辺（量子化した進み）．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StrokeScene {
    pub edge: usize,
    /// 辺の伸び（[`EDGE_STEPS`] が伸びきり）．
    pub edge_step: u8,
    /// この辺で閉じた箱．
    pub closed: Vec<usize>,
    /// 箱の塗り（[`FILL_STEPS`] が塗り終わり）．
    pub fill_step: u8,
}

impl StrokeScene {
    /// 進みを量子化して作る．伸びきって塗り終わっていれば `None`（引き終わった辺として描く）．
    pub fn new(edge: usize, edge_progress: f32, mut closed: Vec<usize>, fill_progress: f32) -> Option<Self> {
        closed.sort_unstable();
        let edge_step = edge_step(edge_progress);
        let fill_step = if closed.is_empty() { FILL_STEPS } else { fill_step(fill_progress) };
        (edge_step < EDGE_STEPS || fill_step < FILL_STEPS).then_some(Self {
            edge,
            edge_step,
            closed,
            fill_step,
        })
    }
}

/// 画像 1 枚の中身．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoardScene {
    pub size: BoardSize,
    /// 引いた辺の集合．
    pub drawn: u64,
    /// 箱の持ち主（`row * cols + col`）．
    pub owners: Vec<Option<Side>>,
    /// 直前の手の辺．
    pub last: Option<usize>,
    /// 直前の手番の他の辺（同じ側が続けて引いたときだけ．並べ替え済み，`last` を含まない）．
    pub turn: Vec<usize>,
    /// 選択中の辺（見せないときは `None`）．
    pub cursor: Option<usize>,
    /// ヒントの辺（並べ替え済み）．
    pub hint: Vec<usize>,
    /// 評価の表示中の未着手の辺: (辺, 色, 値)．評価を表示していないときは空．
    pub evaluations: Vec<(usize, Rgb, i32)>,
    /// 引いている途中の辺．
    pub stroke: Option<StrokeScene>,
}

impl BoardScene {
    /// 辺の無い盤．
    pub fn empty(size: BoardSize) -> Self {
        Self {
            size,
            drawn: 0,
            owners: vec![None; size.boxes()],
            last: None,
            turn: Vec::new(),
            cursor: None,
            hint: Vec::new(),
            evaluations: Vec::new(),
            stroke: None,
        }
    }

    /// 対局の盤面（辺・箱・直前の手番）から作る．カーソル・ヒント・評価・アニメーションは無し．
    pub fn from_game(game: &crate::game::Game) -> Self {
        let mut scene = Self::empty(game.size);
        scene.drawn = game.drawn();
        scene.owners = (0..game.size.boxes()).map(|index| game.owner(index)).collect();
        scene.last = game.last_edge();
        let turn = game.last_turn_edges();
        if turn.len() > 1 {
            scene.turn = turn.into_iter().filter(|&edge| Some(edge) != scene.last).collect();
            scene.turn.sort_unstable();
        }
        scene
    }

    /// アプリの状態から画像の中身を作る．文字の描画（`draw_board`）と同じ条件でカーソル・ヒント・評価を見せる．
    pub fn from_app(app: &App) -> Self {
        let mut scene = Self::from_game(&app.game);
        let size = app.game.size;
        scene.cursor = super::cursor_visible(app).then_some(app.cursor).filter(|&edge| edge < size.edges());
        if let Hint::Edges { edges, .. } = &app.hint {
            scene.hint = edges
                .iter()
                .copied()
                .filter(|&edge| edge < size.edges() && !app.game.is_drawn(edge))
                .collect();
            scene.hint.sort_unstable();
            scene.hint.dedup();
        }
        if app.show_evaluation
            && let Some(evaluation) = app.evaluation()
        {
            scene.evaluations = (0..size.edges())
                .filter(|&edge| !app.game.is_drawn(edge))
                .filter_map(|edge| {
                    let value = evaluation.values.get(edge).copied().flatten()?;
                    let class = evaluation.class(edge)?;
                    Some((edge, edge_class_color(class), value))
                })
                .collect();
        }
        scene.stroke = app
            .stroke
            .as_ref()
            .filter(|stroke| app.game.is_drawn(stroke.edge))
            .and_then(|stroke| StrokeScene::new(stroke.edge, stroke.edge_progress(), stroke.closed.clone(), stroke.fill_progress()));
        scene
    }

    /// 画像の大きさ（セル）．
    pub fn cells_size(&self) -> (u16, u16) {
        board_cells(self.size)
    }

    pub fn is_drawn(&self, edge: usize) -> bool {
        edge < self.size.edges() && self.drawn & (1_u64 << edge) != 0
    }
}

/// 盤の寸法（画素）．
#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    cw: f32,
    ch: f32,
    size: BoardSize,
    /// 点の半径（«整数＋0.5»）．
    dot: f32,
    /// 辺の太さの半分（画素．太さは `2 * half + 1`）．
    half: i32,
}

impl Geometry {
    fn new(cell: CellPixels, size: BoardSize) -> Self {
        let (cw, ch) = (f32::from(cell.width), f32::from(cell.height));
        Self {
            cw,
            ch,
            size,
            dot: dot_radius(cell),
            half: edge_half_width(cell),
        }
    }

    /// 点 `(col, row)` の中心が載る画素（整数）．
    fn dot_pixel(&self, col: usize, row: usize) -> (i32, i32) {
        (
            ((f32::from(BOX_WIDTH) * col as f32 + 0.5) * self.cw).floor() as i32,
            ((f32::from(BOX_HEIGHT) * row as f32 + 0.5) * self.ch).floor() as i32,
        )
    }

    /// 点の縁から先の辺の始まりまでの距離（画素．点の中心から）．
    fn reach(&self) -> i32 {
        self.dot.floor() as i32
    }

    /// 辺の両端の点の中心（画素）と，横の辺か．
    fn edge_ends(&self, edge: usize) -> ((i32, i32), (i32, i32), bool) {
        match self.size.edge(edge) {
            Edge::Horizontal { row, col } => (self.dot_pixel(col, row), self.dot_pixel(col + 1, row), true),
            Edge::Vertical { row, col } => (self.dot_pixel(col, row), self.dot_pixel(col, row + 1), false),
        }
    }

    /// 選択中の辺を囲む枠の外形 `(left, top, right, bottom)`（右・下は含まない）と枠の太さ．
    fn cursor_frame(&self, edge: usize) -> (i32, i32, i32, i32) {
        let ((x0, y0), (x1, y1), horizontal) = self.edge_ends(edge);
        let reach = self.reach() + 2;
        let spread = self.half + 2 + self.cursor_width();
        if horizontal {
            (x0 + reach, y0 - spread, x1 - reach + 1, y0 + spread + 1)
        } else {
            (x0 - spread, y0 + reach, x0 + spread + 1, y1 - reach + 1)
        }
    }

    /// 選択中の辺を囲む枠の太さ（画素）．
    fn cursor_width(&self) -> i32 {
        self.half.max(2)
    }

    /// 箱 `(row, col)` の内側（辺と点の外）の長方形 `(left, top, right, bottom)`（画素．右・下は含まない）．
    fn box_inner(&self, index: usize) -> (i32, i32, i32, i32) {
        let (row, col) = (index / self.size.cols, index % self.size.cols);
        let (x0, y0) = self.dot_pixel(col, row);
        let (x1, y1) = self.dot_pixel(col + 1, row + 1);
        let gap = self.half + 3;
        (x0 + gap + 1, y0 + gap + 1, x1 - gap, y1 - gap)
    }
}

/// 点の半径（画素）．«整数＋0.5» にして，中心の画素から上下左右へ同じ画素数だけ点の色が続くようにする．
pub fn dot_radius(cell: CellPixels) -> f32 {
    let (cw, ch) = (f32::from(cell.width), f32::from(cell.height));
    (ch * 0.24).floor().min((cw * 0.5 - 0.5).floor()).max(1.0) + 0.5
}

/// 辺の太さの半分（画素）．太さは `2 * half + 1`（9×20 画素なら 5）．
pub fn edge_half_width(cell: CellPixels) -> i32 {
    ((f32::from(cell.height) / 10.0).round() as i32).clamp(1, 4)
}

/// 点 `(col, row)` の中心が載る画素（テスト用）．
pub fn dot_pixel(cell: CellPixels, size: BoardSize, col: usize, row: usize) -> (u32, u32) {
    let (x, y) = Geometry::new(cell, size).dot_pixel(col, row);
    (x as u32, y as u32)
}

/// 辺の中点の画素（テスト用）．
pub fn edge_mid_pixel(cell: CellPixels, size: BoardSize, edge: usize) -> (u32, u32) {
    let ((x0, y0), (x1, y1), _) = Geometry::new(cell, size).edge_ends(edge);
    (((x0 + x1) / 2) as u32, ((y0 + y1) / 2) as u32)
}

/// 辺の画素の範囲 `(left, top, right, bottom)`（点の縁から縁まで，太さは直前の手の太さまで．右・下は含まない．テスト用）．
pub fn edge_pixel_box(cell: CellPixels, size: BoardSize, edge: usize) -> (u32, u32, u32, u32) {
    let geometry = Geometry::new(cell, size);
    let ((x0, y0), (x1, y1), horizontal) = geometry.edge_ends(edge);
    let (reach, half) = (geometry.reach() + 1, geometry.half + 1);
    let (l, t, r, b) = if horizontal {
        (x0 + reach, y0 - half, x1 - reach + 1, y0 + half + 1)
    } else {
        (x0 - half, y0 + reach, x0 + half + 1, y1 - reach + 1)
    };
    (l as u32, t as u32, r as u32, b as u32)
}

/// 選択中の辺を囲む枠の範囲 `(left, top, right, bottom)`（右・下は含まない．テスト用）．
pub fn cursor_frame_box(cell: CellPixels, size: BoardSize, edge: usize) -> (u32, u32, u32, u32) {
    let (l, t, r, b) = Geometry::new(cell, size).cursor_frame(edge);
    (l as u32, t as u32, r as u32, b as u32)
}

/// 箱の中心の画素（テスト用）．
pub fn box_center_pixel(cell: CellPixels, size: BoardSize, index: usize) -> (u32, u32) {
    let (l, t, r, b) = Geometry::new(cell, size).box_inner(index);
    (((l + r) / 2) as u32, ((t + b) / 2) as u32)
}

fn paint(rgb: Rgb, alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(rgb.0, rgb.1, rgb.2, alpha));
    paint.anti_alias = true;
    paint
}

fn fill(pixmap: &mut Pixmap, path: &Path, rgb: Rgb, alpha: u8) {
    pixmap.fill_path(path, &paint(rgb, alpha), FillRule::Winding, Transform::identity(), None);
}

fn stroke_path(pixmap: &mut Pixmap, path: &Path, rgb: Rgb, alpha: u8, width: f32) {
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint(rgb, alpha), &stroke, Transform::identity(), None);
}

/// 画素の格子にそろえた長方形を塗る（アンチエイリアスなし．右・下は含まない）．
fn fill_pixels(pixmap: &mut Pixmap, left: i32, top: i32, right: i32, bottom: i32, rgb: Rgb) {
    if right <= left || bottom <= top {
        return;
    }
    if let Some(rect) = tiny_skia::Rect::from_ltrb(left as f32, top as f32, right as f32, bottom as f32) {
        let mut paint = paint(rgb, 255);
        paint.anti_alias = false;
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

fn rounded_rect(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> Option<Path> {
    let radius = radius.min((right - left) / 2.0).min((bottom - top) / 2.0).max(0.0);
    let k = radius * 0.552_284_8;
    let mut builder = PathBuilder::new();
    builder.move_to(left + radius, top);
    builder.line_to(right - radius, top);
    builder.cubic_to(right - radius + k, top, right, top + radius - k, right, top + radius);
    builder.line_to(right, bottom - radius);
    builder.cubic_to(right, bottom - radius + k, right - radius + k, bottom, right - radius, bottom);
    builder.line_to(left + radius, bottom);
    builder.cubic_to(left + radius - k, bottom, left, bottom - radius + k, left, bottom - radius);
    builder.line_to(left, top + radius);
    builder.cubic_to(left, top + radius - k, left + radius - k, top, left + radius, top);
    builder.close();
    builder.finish()
}

/// 辺に沿って太さ `2 * half + 1` の線を，点の縁から縁まで塗る．
fn edge_band(pixmap: &mut Pixmap, geometry: &Geometry, edge: usize, half: i32, rgb: Rgb) {
    let ((x0, y0), (x1, y1), horizontal) = geometry.edge_ends(edge);
    let reach = geometry.reach();
    if horizontal {
        fill_pixels(pixmap, x0 + reach, y0 - half, x1 - reach + 1, y0 + half + 1, rgb);
    } else {
        fill_pixels(pixmap, x0 - half, y0 + reach, x0 + half + 1, y1 - reach + 1, rgb);
    }
}

/// 辺に沿って `half` の太さの破線を塗る（`dash` 画素の線と `gap` 画素の空きを交互に，中点を中心にそろえる）．
fn edge_dashes(pixmap: &mut Pixmap, geometry: &Geometry, edge: usize, half: i32, dash: i32, gap: i32, rgb: Rgb) {
    let ((x0, y0), (x1, y1), horizontal) = geometry.edge_ends(edge);
    let reach = geometry.reach() + 2;
    let (start, end) = if horizontal {
        (x0 + reach, x1 - reach)
    } else {
        (y0 + reach, y1 - reach)
    };
    let length = end - start + 1;
    if length <= 0 {
        return;
    }
    let period = dash + gap;
    let count = ((length + gap) / period).max(1);
    let used = count * period - gap;
    let mut position = start + (length - used) / 2;
    for _ in 0..count {
        let (a, b) = (position, (position + dash).min(end + 1));
        if horizontal {
            fill_pixels(pixmap, a, y0 - half, b, y0 + half + 1, rgb);
        } else {
            fill_pixels(pixmap, x0 - half, a, x0 + half + 1, b, rgb);
        }
        position += period;
    }
}

/// 背景・未着手の辺の点線・点を描く（箱・辺は描かない）．大きさは «セル数 × 1 セルの画素数» にぴったり合う．
pub fn render_board_base(cell: CellPixels, size: BoardSize) -> Pixmap {
    let (width, height) = board_pixel_size(cell, size);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero board image dimensions");
    pixmap.fill(Color::from_rgba8(BG.0, BG.1, BG.2, 255));
    let geometry = Geometry::new(cell, size);
    // 未着手の辺の薄い点線（引いた辺はこの上を太い線で覆う）．
    let mark = (geometry.half - 1).max(0);
    let spacing = (geometry.ch * 0.4).round().max(4.0) as i32;
    for edge in 0..size.edges() {
        edge_dashes(&mut pixmap, &geometry, edge, mark, 2 * mark + 1, spacing, FAINT);
    }
    // 点．
    for row in 0..=size.rows {
        for col in 0..=size.cols {
            let (x, y) = geometry.dot_pixel(col, row);
            if let Some(path) = PathBuilder::from_circle(x as f32 + 0.5, y as f32 + 0.5, geometry.dot) {
                fill(&mut pixmap, &path, TEXT, 255);
            }
        }
    }
    pixmap
}

/// 値の表記（符号と数字）を描く．符号は線で描く（線画フォントに `+`・`-` が無いため）．`anchor` は
/// `(x, y, 揃え)` で，揃えは -1 が左端・0 が中央・1 が右端を `x` に合わせる．`y` は字の中心．
fn draw_value(pixmap: &mut Pixmap, value: i32, anchor: (f32, f32, i8), height: f32, rgb: Rgb) {
    let digits = value.unsigned_abs().to_string();
    let sign = value != 0;
    let sign_width = if sign { height * 0.5 } else { 0.0 };
    let digit_width = height * GLYPH_ASPECT;
    let gap = height * GLYPH_GAP;
    let count = digits.chars().count() as f32;
    let total = sign_width + if sign { gap } else { 0.0 } + count * digit_width + (count - 1.0).max(0.0) * gap;
    let (x, y, align) = anchor;
    let left = match align {
        -1 => x,
        0 => x - total / 2.0,
        _ => x - total,
    };
    let top = y - height / 2.0;
    let width = (height * 0.15).max(1.2);
    let style = TextStyle {
        height,
        width,
        color: rgb,
        alpha: 255,
    };
    let mut cursor = left;
    if sign {
        let mut builder = PathBuilder::new();
        builder.move_to(cursor, y);
        builder.line_to(cursor + sign_width, y);
        if value > 0 {
            builder.move_to(cursor + sign_width / 2.0, y - sign_width / 2.0);
            builder.line_to(cursor + sign_width / 2.0, y + sign_width / 2.0);
        }
        if let Some(path) = builder.finish() {
            stroke_path(pixmap, &path, rgb, 255, width);
        }
        cursor += sign_width + gap;
    }
    for character in digits.chars() {
        if let Some(strokes) = glyph(character) {
            draw_glyph(pixmap, strokes, cursor, top, digit_width, height, style);
        }
        cursor += digit_width + gap;
    }
}

/// 盤の画像を描く道具．背景と点の格子を持っておき，次の画像で使い回す．
#[derive(Default)]
pub struct BoardRenderer {
    base: Option<((BoardSize, CellPixels), Pixmap)>,
    base_builds: usize,
}

impl BoardRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// 背景と点の格子を描いた回数．
    pub fn base_builds(&self) -> usize {
        self.base_builds
    }

    fn base(&mut self, cell: CellPixels, size: BoardSize) -> &Pixmap {
        if self.base.as_ref().is_none_or(|(key, _)| *key != (size, cell)) {
            self.base = Some(((size, cell), render_board_base(cell, size)));
            self.base_builds += 1;
        }
        &self.base.as_ref().expect("base was just built").1
    }

    /// 盤を 1 枚の画像に描く．大きさは «セル数 × 1 セルの画素数» にぴったり合う．
    pub fn render(&mut self, scene: &BoardScene, cell: CellPixels) -> Pixmap {
        let size = scene.size;
        let mut pixmap = self.base(cell, size).clone();
        let geometry = Geometry::new(cell, size);
        let half = geometry.half;
        let stroke = scene.stroke.as_ref();

        // 閉じた箱: 取った側の色の角丸の塗りと，その側の明るい色の細い縁．塗る途中は中心から広がる．
        let corner = (geometry.ch * 0.2).max(2.0);
        for (index, owner) in scene.owners.iter().enumerate().take(size.boxes()) {
            let Some(owner) = *owner else {
                continue;
            };
            let step = match stroke {
                Some(stroke) if stroke.closed.contains(&index) => stroke.fill_step.min(FILL_STEPS),
                _ => FILL_STEPS,
            };
            if step == 0 {
                continue;
            }
            let progress = f32::from(step) / f32::from(FILL_STEPS);
            let (l, t, r, b) = geometry.box_inner(index);
            let (l, t, r, b) = (l as f32, t as f32, r as f32, b as f32);
            let scale = FILL_START_SCALE + (1.0 - FILL_START_SCALE) * progress;
            let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
            let (hw, hh) = ((r - l) / 2.0 * scale, (b - t) / 2.0 * scale);
            let color = mix(BG, box_color(owner), progress);
            if let Some(path) = rounded_rect(cx - hw, cy - hh, cx + hw, cy + hh, corner * scale) {
                fill(&mut pixmap, &path, color, 255);
            }
            if let Some(path) = rounded_rect(cx - hw + 0.75, cy - hh + 0.75, cx + hw - 0.75, cy + hh - 0.75, corner * scale) {
                stroke_path(&mut pixmap, &path, mix(BG, side_color(owner), progress), 150, 1.5);
            }
        }

        // 評価の表示中: 未着手の辺を評価の色の破線で（ヒントの辺はヒントの印を優先）．
        let dash = (geometry.ch * 0.35).round().max(3.0) as i32;
        for &(edge, color, _) in &scene.evaluations {
            if edge >= size.edges() || scene.is_drawn(edge) || scene.hint.contains(&edge) {
                continue;
            }
            edge_dashes(&mut pixmap, &geometry, edge, (half - 1).max(0), dash, (dash / 2).max(2), color);
        }

        // ヒント: 最善の辺を緑の実線で（明滅させない）．
        for &edge in &scene.hint {
            if edge < size.edges() && !scene.is_drawn(edge) {
                edge_band(&mut pixmap, &geometry, edge, half, GREEN);
            }
        }

        // 引いた辺: 中立の灰色．同じ手番の他の辺は薄い黄色，直前の手は黄色で太く．
        for edge in 0..size.edges() {
            if !scene.is_drawn(edge) || stroke.is_some_and(|stroke| stroke.edge == edge && stroke.edge_step < EDGE_STEPS) {
                continue;
            }
            let (rgb, width) = if scene.last == Some(edge) {
                (LAST, half + 1)
            } else if scene.turn.contains(&edge) {
                (TURN, half)
            } else {
                (EDGE, half)
            };
            edge_band(&mut pixmap, &geometry, edge, width, rgb);
        }

        // 伸びている途中の辺: 左（上）の点から伸び，先は丸い．
        if let Some(stroke) = stroke.filter(|stroke| stroke.edge < size.edges() && stroke.edge_step < EDGE_STEPS) {
            let ((x0, y0), (x1, y1), horizontal) = geometry.edge_ends(stroke.edge);
            let reach = geometry.reach();
            let progress = f32::from(stroke.edge_step) / f32::from(EDGE_STEPS);
            let width = half + 1;
            let rgb = if scene.last == Some(stroke.edge) { LAST } else { EDGE };
            let (start, end) = if horizontal {
                (x0 + reach, x1 - reach)
            } else {
                (y0 + reach, y1 - reach)
            };
            let tip = start + ((end - start) as f32 * progress).round() as i32;
            if tip > start {
                if horizontal {
                    fill_pixels(&mut pixmap, start, y0 - width, tip, y0 + width + 1, rgb);
                } else {
                    fill_pixels(&mut pixmap, x0 - width, start, x0 + width + 1, tip, rgb);
                }
            }
            let (tx, ty) = if horizontal {
                (tip as f32, y0 as f32 + 0.5)
            } else {
                (x0 as f32 + 0.5, tip as f32)
            };
            if let Some(path) = PathBuilder::from_circle(tx, ty, width as f32 + 0.5) {
                fill(&mut pixmap, &path, rgb, 255);
            }
        }

        // 評価の数字: 横の辺は下（最下段は上），縦の辺は右（最右列は左）に小さく．
        let label = (geometry.ch * 0.45).max(6.0);
        let offset = half as f32 + 4.0;
        for &(edge, color, value) in &scene.evaluations {
            if edge >= size.edges() || scene.is_drawn(edge) {
                continue;
            }
            let ((x0, y0), (x1, y1), horizontal) = geometry.edge_ends(edge);
            let anchor = if horizontal {
                let cx = (x0 + x1) as f32 / 2.0 + 0.5;
                let below = matches!(size.edge(edge), Edge::Horizontal { row, .. } if row < size.rows);
                let cy = y0 as f32 + 0.5 + if below { offset + label / 2.0 } else { -(offset + label / 2.0) };
                (cx, cy, 0)
            } else {
                let cy = (y0 + y1) as f32 / 2.0 + 0.5;
                let right = matches!(size.edge(edge), Edge::Vertical { col, .. } if col < size.cols);
                if right {
                    (x0 as f32 + 0.5 + offset, cy, -1)
                } else {
                    (x0 as f32 + 0.5 - offset, cy, 1)
                }
            };
            draw_value(&mut pixmap, value, anchor, label, color);
        }

        // 選択中の辺: 辺を囲む白い枠（点には重ねない）．
        if let Some(edge) = scene.cursor.filter(|&edge| edge < size.edges()) {
            let (l, t, r, b) = geometry.cursor_frame(edge);
            let frame = geometry.cursor_width();
            fill_pixels(&mut pixmap, l, t, r, t + frame, CURSOR);
            fill_pixels(&mut pixmap, l, b - frame, r, b, CURSOR);
            fill_pixels(&mut pixmap, l, t, l + frame, b, CURSOR);
            fill_pixels(&mut pixmap, r - frame, t, r, b, CURSOR);
        }
        pixmap
    }
}

/// 盤を 1 枚の画像に描く（持っておく物なしに，毎回すべて描く）．
pub fn render_board(scene: &BoardScene, cell: CellPixels) -> Pixmap {
    BoardRenderer::new().render(scene, cell)
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoardImageKey {
    pub scene: BoardScene,
    pub cell_pixels: CellPixels,
}

/// 盤の画像と protocol のキャッシュ．
pub struct BoardImageCache {
    images: ImageCache<BoardImageKey>,
    renderer: BoardRenderer,
}

impl Default for BoardImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl BoardImageCache {
    pub fn new() -> Self {
        Self {
            images: ImageCache::new(CACHE_LIMIT),
            renderer: BoardRenderer::new(),
        }
    }

    /// これまでに画像と protocol を作った回数．
    pub fn build_count(&self) -> usize {
        self.images.build_count()
    }

    /// 背景と点の格子を描いた回数．
    pub fn base_builds(&self) -> usize {
        self.renderer.base_builds()
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// `key` の画像を持っているか．
    pub fn contains(&self, key: &BoardImageKey) -> bool {
        self.images.contains(key)
    }

    pub fn clear(&mut self) {
        self.images.clear();
    }

    /// 盤の protocol を返す．同じ鍵の protocol があれば作り直さない．
    pub fn protocol(&mut self, detection: &GraphicsDetection, scene: &BoardScene) -> Option<&Protocol> {
        let (columns, rows) = scene.cells_size();
        let renderer = &mut self.renderer;
        self.images.protocol(
            detection,
            Size::new(columns, rows),
            |cell_pixels| BoardImageKey {
                scene: scene.clone(),
                cell_pixels,
            },
            |cell_pixels| renderer.render(scene, cell_pixels),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{EdgeClass, EdgeEvaluation, Stroke};
    use crate::game::{Game, parse_edge};
    use crate::graphics::{GraphicsMode, GraphicsReason};
    use crate::ui::{BLUE_BOX, CURSOR, DANGER, RED_BOX, YELLOW};
    use std::time::{Duration, Instant};
    use term_graphics::image_cache::pixmap_to_image;

    const CELL: CellPixels = CellPixels::new(9, 20);
    const CELLS: [CellPixels; 4] = [CELL, CellPixels::new(8, 16), CellPixels::new(10, 21), CellPixels::new(7, 15)];

    fn size(cols: usize, rows: usize) -> BoardSize {
        BoardSize::new(cols, rows).unwrap()
    }

    fn sizes() -> [BoardSize; 6] {
        [size(2, 2), size(3, 3), size(5, 5), size(5, 2), size(2, 5), size(4, 3)]
    }

    fn rgb_at(pixmap: &Pixmap, x: u32, y: u32) -> Rgb {
        let pixel = pixmap.pixel(x, y).expect("pixel inside the image");
        (pixel.red(), pixel.green(), pixel.blue())
    }

    fn pixels_in(pixmap: &Pixmap, (l, t, r, b): (u32, u32, u32, u32)) -> Vec<Rgb> {
        (t..b.min(pixmap.height()))
            .flat_map(|y| (l..r.min(pixmap.width())).map(move |x| (x, y)))
            .map(|(x, y)| rgb_at(pixmap, x, y))
            .collect()
    }

    fn all_pixels(pixmap: &Pixmap) -> Vec<Rgb> {
        pixmap.pixels().iter().map(|p| (p.red(), p.green(), p.blue())).collect()
    }

    fn edge_pixels(pixmap: &Pixmap, cell: CellPixels, board: BoardSize, edge: usize) -> Vec<Rgb> {
        pixels_in(pixmap, edge_pixel_box(cell, board, edge))
    }

    fn mid(pixmap: &Pixmap, cell: CellPixels, board: BoardSize, edge: usize) -> Rgb {
        let (x, y) = edge_mid_pixel(cell, board, edge);
        rgb_at(pixmap, x, y)
    }

    /// 辺を数本引き，箱を 2 つ（あなた・CPU）閉じた盤．直前の手と手番の辺は無し．
    fn some_edges(board: BoardSize) -> BoardScene {
        let mut scene = BoardScene::empty(board);
        for (index, side) in [(0, Side::Human), (board.boxes() - 1, Side::Cpu)] {
            let (row, col) = (index / board.cols, index % board.cols);
            for edge in board.box_edges(row, col) {
                scene.drawn |= 1 << edge;
            }
            scene.owners[index] = Some(side);
        }
        scene.drawn |= 1 << board.horizontal(1, board.cols - 1);
        scene
    }

    #[test]
    fn image_size_is_cells_times_cell_pixels_for_every_board_size() {
        for cell in CELLS {
            for board in sizes() {
                let pixmap = render_board(&BoardScene::empty(board), cell);
                let (columns, rows) = board_cells(board);
                assert_eq!((columns, rows), (board.cols as u16 * 6 + 1, board.rows as u16 * 3 + 1));
                assert_eq!(pixmap.width(), u32::from(columns) * u32::from(cell.width), "{cell:?} {board:?}");
                assert_eq!(pixmap.height(), u32::from(rows) * u32::from(cell.height), "{cell:?} {board:?}");
                assert_eq!(pixmap_to_image(pixmap).dimensions(), board_pixel_size(cell, board));
            }
        }
        assert_eq!(board_pixel_size(CELL, size(5, 5)), (279, 320));
    }

    #[test]
    fn dots_are_round_and_at_the_text_dot_cells() {
        for cell in CELLS {
            for board in sizes() {
                let pixmap = render_board(&BoardScene::empty(board), cell);
                let radius = dot_radius(cell).floor() as u32;
                for row in 0..=board.rows {
                    for col in 0..=board.cols {
                        let (x, y) = dot_pixel(cell, board, col, row);
                        // 点の中心は文字の描画の `●` のセルの中．
                        assert_eq!(x / u32::from(cell.width), col as u32 * 6, "{cell:?} {board:?}");
                        assert_eq!(y / u32::from(cell.height), row as u32 * 3, "{cell:?} {board:?}");
                        assert_eq!(rgb_at(&pixmap, x, y), TEXT);
                        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let px = (x as i32 + dx * radius as i32 - dx) as u32;
                            let py = (y as i32 + dy * radius as i32 - dy) as u32;
                            assert_eq!(rgb_at(&pixmap, px, py), TEXT, "{cell:?} {board:?} ({col},{row}) {dx},{dy}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn drawn_edges_have_pixels_and_undrawn_edges_do_not() {
        for cell in CELLS {
            for board in sizes() {
                let scene = some_edges(board);
                let pixmap = render_board(&scene, cell);
                for edge in 0..board.edges() {
                    let pixels = edge_pixels(&pixmap, cell, board, edge);
                    if scene.is_drawn(edge) {
                        assert_eq!(mid(&pixmap, cell, board, edge), EDGE, "{cell:?} {board:?} {edge}");
                    } else {
                        assert!(!pixels.contains(&EDGE), "{cell:?} {board:?} undrawn {edge} has the edge colour");
                        assert!(pixels.contains(&FAINT), "{cell:?} {board:?} undrawn {edge} has no faint mark");
                    }
                }
                assert!(!all_pixels(&render_board(&BoardScene::empty(board), cell)).contains(&EDGE));
            }
        }
    }

    #[test]
    fn closed_boxes_have_the_colour_of_their_side() {
        for cell in CELLS {
            for board in sizes() {
                let scene = some_edges(board);
                let pixmap = render_board(&scene, cell);
                for (index, owner) in scene.owners.iter().enumerate() {
                    let (x, y) = box_center_pixel(cell, board, index);
                    let expected = match owner {
                        Some(Side::Human) => BLUE_BOX,
                        Some(Side::Cpu) => RED_BOX,
                        None => BG,
                    };
                    assert_eq!(rgb_at(&pixmap, x, y), expected, "{cell:?} {board:?} box {index}");
                }
            }
        }
    }

    #[test]
    fn the_last_move_is_yellow_and_the_rest_of_the_turn_faint_yellow() {
        let board = size(3, 3);
        for cell in CELLS {
            let mut scene = some_edges(board);
            let [top, bottom, left, right] = board.box_edges(0, 0);
            scene.last = Some(right);
            scene.turn = vec![top, left];
            let pixmap = render_board(&scene, cell);
            assert_eq!(mid(&pixmap, cell, board, right), LAST);
            assert_eq!(mid(&pixmap, cell, board, top), TURN);
            assert_eq!(mid(&pixmap, cell, board, left), TURN);
            assert_eq!(mid(&pixmap, cell, board, bottom), EDGE);
            // 直前の手は他の辺より太い．
            let count = |edge: usize, rgb: Rgb| edge_pixels(&pixmap, cell, board, edge).iter().filter(|&&p| p == rgb).count();
            assert!(count(right, LAST) > count(bottom, EDGE), "{cell:?}");
            let plain = all_pixels(&render_board(&some_edges(board), cell));
            assert!(!plain.contains(&LAST) && !plain.contains(&TURN), "{cell:?}");
        }
    }

    #[test]
    fn cursor_hint_and_evaluation_colours() {
        let board = size(3, 3);
        let undrawn: Vec<usize> = {
            let scene = some_edges(board);
            (0..board.edges()).filter(|&edge| !scene.is_drawn(edge)).collect()
        };
        let (cursor, hint, best, same, worse) = (undrawn[0], undrawn[1], undrawn[2], undrawn[3], undrawn[4]);
        for cell in CELLS {
            let plain = all_pixels(&render_board(&some_edges(board), cell));
            for color in [CURSOR, GREEN, YELLOW, DANGER] {
                assert!(!plain.contains(&color), "{cell:?} {color:?} on the plain board");
            }

            // カーソル: 白い枠は選択中の辺のまわりだけ．引いた辺にも出る．
            for target in [cursor, board.horizontal(0, 0)] {
                let mut scene = some_edges(board);
                scene.cursor = Some(target);
                let pixmap = render_board(&scene, cell);
                let (l, t, r, b) = cursor_frame_box(cell, board, target);
                let mut inside = 0;
                for y in 0..pixmap.height() {
                    for x in 0..pixmap.width() {
                        if rgb_at(&pixmap, x, y) == CURSOR {
                            assert!(x >= l && x < r && y >= t && y < b, "{cell:?} cursor pixel ({x}, {y}) outside the frame");
                            inside += 1;
                        }
                    }
                }
                assert!(inside > 20, "{cell:?} cursor frame has {inside} pixels");
                assert_eq!(rgb_at(&pixmap, l, t), CURSOR);
                assert_eq!(rgb_at(&pixmap, r - 1, b - 1), CURSOR);
            }

            // ヒント: 緑の実線（明滅しない）．
            let mut scene = some_edges(board);
            scene.hint = vec![hint];
            let pixmap = render_board(&scene, cell);
            for edge in 0..board.edges() {
                assert_eq!(
                    edge_pixels(&pixmap, cell, board, edge).contains(&GREEN),
                    edge == hint,
                    "{cell:?} hint at {edge}"
                );
            }
            assert_eq!(mid(&pixmap, cell, board, hint), GREEN);

            // 評価の 3 色: 最善（緑）・同区分（黄）・悪化（赤）．
            let mut scene = some_edges(board);
            scene.evaluations = vec![
                (best, edge_class_color(EdgeClass::Best), 3),
                (same, edge_class_color(EdgeClass::SameResult), 1),
                (worse, edge_class_color(EdgeClass::WorseResult), -5),
            ];
            let pixmap = render_board(&scene, cell);
            for (edge, color) in [(best, GREEN), (same, YELLOW), (worse, DANGER)] {
                let pixels = edge_pixels(&pixmap, cell, board, edge);
                assert!(pixels.contains(&color), "{cell:?} evaluation colour {color:?} missing on {edge}");
                for other in [GREEN, YELLOW, DANGER].into_iter().filter(|&other| other != color) {
                    assert!(!pixels.contains(&other), "{cell:?} {other:?} on {edge}");
                }
            }
            for edge in undrawn.iter().copied().filter(|edge| ![best, same, worse].contains(edge)) {
                let pixels = edge_pixels(&pixmap, cell, board, edge);
                for color in [GREEN, YELLOW, DANGER] {
                    assert!(!pixels.contains(&color), "{cell:?} {color:?} on unevaluated {edge}");
                }
            }
            // 数字（辺の脇）は評価の色で描かれ，画像のどこかに出る．
            assert!(
                all_pixels(&pixmap).iter().filter(|&&p| p == DANGER).count()
                    > edge_pixels(&pixmap, cell, board, worse).iter().filter(|&&p| p == DANGER).count()
            );
        }
    }

    #[test]
    fn stroke_progress_changes_pixels_and_key_and_the_same_state_keeps_the_key() {
        let board = size(3, 3);
        let mut game = Game::new(board, Side::Human);
        for name in ["a1-b1", "a1-a2", "b1-b2"] {
            game.play(parse_edge(name, board).unwrap()).unwrap();
        }
        let closing = parse_edge("a2-b2", board).unwrap();
        game.play(closing).unwrap();
        let mut start = BoardScene::from_game(&game);
        start.stroke = StrokeScene::new(closing, 0.0, vec![0], 0.0);
        let mut end = BoardScene::from_game(&game);
        end.stroke = StrokeScene::new(closing, 1.0, vec![0], 1.0);
        assert_eq!(end.stroke, None, "a finished stroke is drawn as a drawn edge");
        let key = |scene: &BoardScene| BoardImageKey {
            scene: scene.clone(),
            cell_pixels: CELL,
        };
        assert_ne!(key(&start), key(&end));
        assert_eq!(key(&start), key(&start.clone()));
        assert_eq!(edge_step(0.49), edge_step(0.51), "nearby progress shares one image");
        let (small, large) = (render_board(&start, CELL), render_board(&end, CELL));
        assert_ne!(small.data(), large.data());
        // 引き始めは辺の大部分が無く，箱も塗られていない．引き終わりは辺が黄色で，箱が赤い（4 手目の CPU が閉じた）．
        assert_eq!(game.owner(0), Some(Side::Cpu));
        assert_ne!(mid(&small, CELL, board, closing), LAST);
        assert_eq!(mid(&large, CELL, board, closing), LAST);
        let (x, y) = box_center_pixel(CELL, board, 0);
        assert_eq!(rgb_at(&small, x, y), BG);
        assert_eq!(rgb_at(&large, x, y), RED_BOX);
        // 伸びきって塗る途中: 辺は伸びきり，箱は途中の色．
        let mut filling = BoardScene::from_game(&game);
        filling.stroke = StrokeScene::new(closing, 1.0, vec![0], 0.5);
        let pixmap = render_board(&filling, CELL);
        assert_eq!(mid(&pixmap, CELL, board, closing), LAST);
        let centre = rgb_at(&pixmap, x, y);
        assert!(centre != BG && centre != RED_BOX, "{centre:?}");
        assert_ne!(key(&filling), key(&start));
        assert_ne!(key(&filling), key(&end));
        // 途中の辺は左の点から伸びる．
        let mut half_way = BoardScene::from_game(&game);
        half_way.stroke = StrokeScene::new(closing, 0.5, vec![0], 0.0);
        let pixmap = render_board(&half_way, CELL);
        let (l, t, r, b) = edge_pixel_box(CELL, board, closing);
        let row = (t + b) / 2;
        assert_eq!(rgb_at(&pixmap, l + 1, row), LAST);
        assert_ne!(rgb_at(&pixmap, r - 2, row), LAST);
    }

    #[test]
    fn the_base_is_deterministic_and_built_once_per_size_and_cell() {
        let board = size(3, 3);
        assert_eq!(render_board_base(CELL, board).data(), render_board_base(CELL, board).data());
        let mut renderer = BoardRenderer::new();
        let scene = some_edges(board);
        let first = renderer.render(&scene, CELL);
        let second = renderer.render(&scene, CELL);
        assert_eq!(first.data(), second.data());
        assert_eq!(first.data(), render_board(&scene, CELL).data(), "the cached base changes the image");
        assert_eq!(renderer.base_builds(), 1);
        renderer.render(&some_edges(size(5, 5)), CELL);
        renderer.render(&some_edges(size(5, 5)), CellPixels::new(8, 16));
        assert_eq!(renderer.base_builds(), 3);
    }

    #[test]
    fn scene_from_app_follows_the_game() {
        let board = size(3, 3);
        let mut app = App::with_size(board);
        app.start();
        assert!(app.human_can_act());
        app.cursor = 5;
        app.hint = Hint::Edges {
            edges: vec![7, 2],
            value: 1,
            exact: true,
        };
        let scene = BoardScene::from_app(&app);
        assert_eq!(scene.cursor, Some(5));
        assert_eq!(scene.hint, vec![2, 7]);
        assert!(scene.evaluations.is_empty());
        assert_eq!(scene, BoardScene::from_app(&app));
        // 評価は表示中だけ鍵に入る．
        let table = crate::solver::table(size(2, 2)).unwrap();
        let mut small = App::with_size(size(2, 2));
        small.start();
        small.analysis = crate::app::Analysis::Ready(EdgeEvaluation::from_table(&small.game, &table));
        assert!(BoardScene::from_app(&small).evaluations.is_empty());
        small.show_evaluation = true;
        let evaluations = BoardScene::from_app(&small).evaluations;
        assert_eq!(evaluations.len(), size(2, 2).edges());
        // 引いている途中の辺．
        app.hint = Hint::None;
        let edge = app.cursor;
        app.game.play(edge).unwrap();
        app.stroke = Some(Stroke {
            edge,
            by: Side::Human,
            closed: Vec::new(),
            started: Instant::now(),
        });
        let scene = BoardScene::from_app(&app);
        assert_eq!(scene.stroke.as_ref().map(|stroke| stroke.edge), Some(edge));
        assert_eq!(scene.cursor, None, "the cursor is hidden while the edge is drawn");
        app.stroke.as_mut().unwrap().started = Instant::now() - Duration::from_secs(1);
        assert_eq!(BoardScene::from_app(&app).stroke, None);
    }

    #[test]
    fn cache_builds_once_per_key() {
        let mut detection = GraphicsDetection {
            mode: GraphicsMode::Kitty,
            cell_pixels: Some(CELL),
            reason: GraphicsReason::QueryUnavailable,
        };
        let mut cache = BoardImageCache::new();
        let one = some_edges(size(3, 3));
        assert!(cache.protocol(&GraphicsDetection::default(), &one).is_none());
        assert_eq!(cache.build_count(), 0);
        assert!(cache.protocol(&detection, &one).is_some());
        assert!(cache.protocol(&detection, &one.clone()).is_some());
        assert_eq!(cache.build_count(), 1, "rebuilt for the same scene");
        let mut two = one.clone();
        two.cursor = Some(1);
        assert!(cache.protocol(&detection, &two).is_some());
        assert_eq!(cache.build_count(), 2);
        assert_eq!(cache.base_builds(), 1, "the base was redrawn for the same size");
        detection.cell_pixels = Some(CELLS[1]);
        assert!(cache.protocol(&detection, &two).is_some());
        assert_eq!((cache.build_count(), cache.len()), (3, 1));
    }

    /// 全ての辺が引かれ，箱が交互に塗られた盤．
    fn full_scene(board: BoardSize) -> BoardScene {
        let mut scene = BoardScene::empty(board);
        scene.drawn = board.full_mask();
        for (index, owner) in scene.owners.iter_mut().enumerate() {
            *owner = Some(if (index / board.cols + index % board.cols).is_multiple_of(2) {
                Side::Human
            } else {
                Side::Cpu
            });
        }
        scene.last = Some(board.edges() - 1);
        scene.turn = vec![0, 1];
        scene.cursor = Some(3);
        scene
    }

    fn played(board: BoardSize, moves: &[&str]) -> Game {
        let mut game = Game::new(board, Side::Human);
        for name in moves {
            game.play(parse_edge(name, board).unwrap()).unwrap();
        }
        game
    }

    /// 盤の画像を PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
    #[test]
    #[ignore]
    fn board_image_png_export() {
        let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
            println!("UI_IMAGE_PNG_DIR is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let board = size(3, 3);

        // 対局中: CPU が 2 箱続けて取った後の人の手番．カーソルと直前の手番．
        let game = played(
            board,
            &[
                "a1-b1", "a1-a2", "b1-b2", "c3-d3", "b3-b4", "a2-b2", "d1-d2", "c1-c2", "b2-c2", "c1-d1", "b1-c1", "c2-d2",
            ],
        );
        let mut play = BoardScene::from_game(&game);
        play.cursor = Some(parse_edge("b3-c3", board).unwrap());

        // 評価の 3 色（全解析の表から）: 決まった順に辺を引いていき，3 色がそろう最初の局面．
        let table = crate::solver::table(board).unwrap();
        let order: Vec<usize> = (0..board.edges()).map(|index| (index * 7 + 3) % board.edges()).collect();
        let mut game = Game::new(board, Side::Human);
        let mut eval = None;
        for &edge in &order {
            game.play(edge).unwrap();
            let evaluation = EdgeEvaluation::from_table(&game, &table);
            let classes: Vec<EdgeClass> = (0..board.edges()).filter_map(|edge| evaluation.class(edge)).collect();
            if [EdgeClass::Best, EdgeClass::SameResult, EdgeClass::WorseResult]
                .iter()
                .all(|class| classes.contains(class))
            {
                let mut scene = BoardScene::from_game(&game);
                scene.cursor = (0..board.edges()).find(|&edge| evaluation.class(edge) == Some(EdgeClass::WorseResult));
                scene.evaluations = (0..board.edges())
                    .filter_map(|edge| Some((edge, edge_class_color(evaluation.class(edge)?), evaluation.values[edge]?)))
                    .collect();
                eval = Some(scene);
                break;
            }
        }
        let eval = eval.expect("a position with all three evaluation colours");

        // 辺が伸びる途中（箱を閉じる辺）．
        let closing = parse_edge("a2-b2", board).unwrap();
        let game = played(board, &["a1-b1", "a1-a2", "b1-b2", "c3-d3", "a2-b2"]);
        let mut anim = BoardScene::from_game(&game);
        anim.stroke = StrokeScene::new(closing, 0.5, vec![0], 0.0);

        let large = size(5, 5);
        let game = played(
            large,
            &["c3-d3", "a1-b1", "e6-f6", "a1-a2", "b1-b2", "a2-b2", "f1-f2", "d4-d5", "a6-b6", "c4-d4"],
        );
        let mut five = BoardScene::from_game(&game);
        five.cursor = Some(parse_edge("c4-c5", large).unwrap());
        five.hint = vec![parse_edge("e1-f1", large).unwrap()];

        let wide = size(5, 2);
        let mut five_two = BoardScene::from_game(&played(wide, &["a1-b1", "a1-a2", "b1-b2", "a2-b2", "e3-f3", "f2-f3"]));
        five_two.cursor = Some(parse_edge("c2-d2", wide).unwrap());

        for (name, scene) in [
            ("board_play_9x20.png", play),
            ("board_eval_9x20.png", eval),
            ("board_anim_9x20.png", anim),
            ("board_5x5_9x20.png", five),
            ("board_5x2_9x20.png", five_two),
            ("board_full_5x5_9x20.png", full_scene(large)),
        ] {
            let path = dir.join(name);
            pixmap_to_image(render_board(&scene, CELL)).save(&path).unwrap();
            println!("wrote {}", path.display());
        }
    }

    /// 盤の画像 1 回の作成時間（1 セル 9×20 画素，5×5）．全ての辺が引かれた状態と辺が伸びる途中は release で 2 ms 以内．
    /// 背景と点の格子は，実際の描画と同じく前の画像から使い回す．評価の数字を描いた状態は参考に出す．
    #[test]
    #[ignore]
    fn board_image_render_time() {
        let board = size(5, 5);
        let full = full_scene(board);
        let mut growing = full.clone();
        let edge = board.edges() - 1;
        growing.stroke = StrokeScene::new(edge, 0.5, vec![board.boxes() - 1], 0.0);
        let mut evaluated = BoardScene::empty(board);
        evaluated.cursor = Some(0);
        evaluated.evaluations = (0..board.edges())
            .map(|edge| {
                let class = [EdgeClass::Best, EdgeClass::SameResult, EdgeClass::WorseResult][edge % 3];
                (edge, edge_class_color(class), edge as i32 - 30)
            })
            .collect();
        let mut renderer = BoardRenderer::new();
        for (name, scene, judged) in [("full", full, true), ("growing", growing, true), ("evaluation", evaluated, false)] {
            let runs = 300_u32;
            for _ in 0..20 {
                std::hint::black_box(renderer.render(&scene, CELL));
            }
            let started = Instant::now();
            for _ in 0..runs {
                std::hint::black_box(pixmap_to_image(renderer.render(std::hint::black_box(&scene), CELL)));
            }
            let elapsed = started.elapsed() / runs;
            let (width, height) = board_pixel_size(CELL, scene.size);
            println!(
                "board image {name} 5x5 ({width}x{height} px): {:.3} ms per image",
                elapsed.as_secs_f64() * 1000.0
            );
            if judged && !cfg!(debug_assertions) {
                assert!(elapsed.as_secs_f64() < 0.002, "board image {name} took {elapsed:?}");
            }
        }
        let started = Instant::now();
        for _ in 0..20 {
            std::hint::black_box(render_board(&full_scene(board), CELL));
        }
        println!(
            "board image from scratch (with the base): {:.3} ms per image",
            started.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
    }
}
