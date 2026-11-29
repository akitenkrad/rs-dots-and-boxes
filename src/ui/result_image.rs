//! 結果画面の画像: 最終局面の縮図と，評価の推移の帯（設計書 §4.1・§5.4）．
//!
//! 縮図は最終局面の小さな盤で，閉じた箱を取った側の色（あなた青・CPU 赤）で塗り，引いた辺を灰色の線で，点を白い丸で描く．
//! 帯は 1 手（辺 1 本）1 区画で，各手を引いた後の局面の値（`analysis::evaluation_trail`）を
//! «勝ち・優勢＝表示する側の色，引き分け・互角＝中立の色，負け・劣勢＝相手の色» で塗り，悪手の区画の上に指した側の色の三角を付ける．
//! どちらも大きさは «セル数 × 1 セルの画素数» にぴったり合わせる．
//! [`ResultImageCache`] は «中身＋1 セルの画素数＋セル数» を鍵に，画像と protocol を作り直さずに使い回す．

use ratatui::layout::Size;
use ratatui_image::protocol::Protocol;
use term_graphics::image_cache::ImageCache;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use super::{BG, EDGE, Rgb, TEXT, side_color};
use crate::analysis::{Standing, TrailPoint};
use crate::game::{BoardSize, Game, Side};
use crate::graphics::{CellPixels, GraphicsDetection};

/// 縮図の幅と高さ（セル）．
pub const MINI_COLUMNS: u16 = 8;
pub const MINI_ROWS: u16 = 5;
/// 帯の高さ（セル）．
pub const BAND_ROWS: u16 = 2;
/// 1 区画の最小の幅（画素）．これより細くなるときは最後の «帯の幅 ÷ 2» 手だけを描く．
pub const MIN_SEGMENT_PIXELS: u32 = 2;
/// 引き分け・互角の区画の色（どちらの側の色とも違う中立の灰色）．
pub const NEUTRAL: Rgb = (138, 138, 160);

/// 同時に持っておく画像（protocol）の数の上限．
const CACHE_LIMIT: usize = 16;

/// 側の色（あなた青・CPU 赤．盤と同じ）．
pub fn side_rgb(side: Side) -> Rgb {
    side_color(side)
}

/// 縮図の中身: 盤の大きさ，引いた辺，箱の持ち主．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MiniScene {
    pub size: BoardSize,
    /// 引いた辺の集合．
    pub drawn: u64,
    /// 箱の持ち主（`row * cols + col`）．
    pub owners: Vec<Option<Side>>,
}

impl MiniScene {
    /// 対局の最終局面から作る．
    pub fn final_position(game: &Game) -> Self {
        Self {
            size: game.size,
            drawn: game.drawn(),
            owners: (0..game.size.boxes()).map(|index| game.owner(index)).collect(),
        }
    }
}

/// 縮図の寸法（画素）: 左上の点の中心，点の間隔．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniGeometry {
    pub left: f32,
    pub top: f32,
    pub pitch: f32,
}

impl MiniGeometry {
    pub fn new(size: BoardSize, cell: CellPixels, columns: u16, rows: u16) -> Self {
        let width = f32::from(columns) * f32::from(cell.width);
        let height = f32::from(rows) * f32::from(cell.height);
        // 周りに点の間隔の 0.4 ずつの余白を取り，縦横の短い方に合わせて正方の箱を並べる．
        let pitch = (width / (size.cols as f32 + 0.8)).min(height / (size.rows as f32 + 0.8)).floor().max(3.0);
        Self {
            left: ((width - pitch * size.cols as f32) / 2.0).floor() + 0.5,
            top: ((height - pitch * size.rows as f32) / 2.0).floor() + 0.5,
            pitch,
        }
    }

    /// 点 `(col, row)` の中心（画素）．
    pub fn dot(&self, col: usize, row: usize) -> (f32, f32) {
        (self.left + self.pitch * col as f32, self.top + self.pitch * row as f32)
    }

    /// 箱 `index` の中心（画素）．
    pub fn box_center(&self, size: BoardSize, index: usize) -> (f32, f32) {
        let (row, col) = (index / size.cols, index % size.cols);
        let (x, y) = self.dot(col, row);
        (x + self.pitch / 2.0, y + self.pitch / 2.0)
    }

    /// 点の半径．
    pub fn dot_radius(&self) -> f32 {
        (self.pitch * 0.13).max(1.5)
    }

    /// 辺の太さの半分．
    pub fn edge_half(&self) -> f32 {
        (self.pitch * 0.05).max(0.75)
    }
}

/// 最終局面の縮図を `columns` × `rows` セルの画像に描く．
pub fn render_mini(scene: &MiniScene, cell: CellPixels, columns: u16, rows: u16) -> Pixmap {
    let width = u32::from(columns) * u32::from(cell.width);
    let height = u32::from(rows) * u32::from(cell.height);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero mini dimensions");
    pixmap.fill(color(BG, 255));
    let size = scene.size;
    let geometry = MiniGeometry::new(size, cell, columns, rows);
    let half = geometry.edge_half();
    // 箱（辺の内側を取った側の色で塗る）．
    for (index, owner) in scene.owners.iter().enumerate() {
        let Some(owner) = owner else {
            continue;
        };
        let (row, col) = (index / size.cols, index % size.cols);
        let (x, y) = geometry.dot(col, row);
        let inset = half + 1.0;
        if let Some(rect) = Rect::from_xywh(x + inset, y + inset, geometry.pitch - 2.0 * inset, geometry.pitch - 2.0 * inset) {
            pixmap.fill_rect(rect, &solid(side_color(*owner)), Transform::identity(), None);
        }
    }
    // 引いた辺．
    for edge in 0..size.edges() {
        if scene.drawn & (1_u64 << edge) == 0 {
            continue;
        }
        let ((x0, y0), (x1, y1)) = match size.edge(edge) {
            crate::game::Edge::Horizontal { row, col } => (geometry.dot(col, row), geometry.dot(col + 1, row)),
            crate::game::Edge::Vertical { row, col } => (geometry.dot(col, row), geometry.dot(col, row + 1)),
        };
        if let Some(rect) = Rect::from_ltrb(x0.min(x1) - half, y0.min(y1) - half, x0.max(x1) + half, y0.max(y1) + half) {
            pixmap.fill_rect(rect, &solid(EDGE), Transform::identity(), None);
        }
    }
    // 点．
    for row in 0..=size.rows {
        for col in 0..=size.cols {
            let (x, y) = geometry.dot(col, row);
            if let Some(path) = PathBuilder::from_circle(x, y, geometry.dot_radius()) {
                let mut paint = solid(TEXT);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
    pixmap
}

/// 帯の 1 区画の絵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BandSegment {
    /// 区画の色（勝ち・優勢＝表示する側の色・引き分け・互角＝中立・負け・劣勢＝相手の色）．
    pub color: Rgb,
    /// 悪手なら，指した側の色（三角の印の色）．
    pub blunder: Option<Rgb>,
}

/// 段階の色: 勝ち・優勢＝`perspective` の色，引き分け・互角＝[`NEUTRAL`]，負け・劣勢＝相手の色．
pub fn standing_color(standing: Standing, perspective: Side) -> Rgb {
    match standing {
        Standing::Ahead => side_color(perspective),
        Standing::Even => NEUTRAL,
        Standing::Behind => side_color(perspective.other()),
    }
}

/// 帯の値を区画の絵にする．
pub fn band_segments(points: &[TrailPoint], perspective: Side) -> Vec<BandSegment> {
    points
        .iter()
        .map(|point| BandSegment {
            color: standing_color(point.standing, perspective),
            blunder: point.blunder.then(|| side_color(point.mover)),
        })
        .collect()
}

/// 帯をどう切り詰めるか．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandWindow {
    /// 前を省いたか（左端の 1 セルに «…» を出し，画像はその右から始まる）．
    pub ellipsis: bool,
    /// 描く最初の手（0 始まり）．
    pub start: usize,
    /// 画像の幅（セル）．
    pub columns: u16,
}

/// `count` 手を `columns` セルの帯に描くときの切り詰め方．1 区画が [`MIN_SEGMENT_PIXELS`] 未満になるなら，
/// 左端の 1 セルを «…» に使い，残りの幅で最後の «帯の幅 ÷ 2» 手だけを描く（rs-gomoku・rs-connect-four と同じ）．
pub fn band_window(count: usize, columns: u16, cell_pixels: CellPixels) -> BandWindow {
    let width = u32::from(columns) * u32::from(cell_pixels.width);
    if count as u64 * u64::from(MIN_SEGMENT_PIXELS) <= u64::from(width) || columns < 2 {
        return BandWindow {
            ellipsis: false,
            start: 0,
            columns,
        };
    }
    let columns = columns - 1;
    let visible = (u32::from(columns) * u32::from(cell_pixels.width) / MIN_SEGMENT_PIXELS) as usize;
    BandWindow {
        ellipsis: true,
        start: count.saturating_sub(visible),
        columns,
    }
}

/// `count` 区画のうち `index` 番目の左右の端（画素．右端は含まない）．
pub fn segment_span(index: usize, count: usize, width: u32) -> (u32, u32) {
    let count = count.max(1) as u64;
    let left = (index as u64 * u64::from(width) / count) as u32;
    let right = ((index as u64 + 1) * u64::from(width) / count) as u32;
    (left, right)
}

/// 帯の画像の縦の配置（画素）: 上の `marker` に悪手の三角，下の `bar` に区画を描く．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandRows {
    pub marker_top: f32,
    pub marker_bottom: f32,
    pub bar_top: f32,
    pub bar_bottom: f32,
}

pub fn band_rows(height: u32) -> BandRows {
    let height = height as f32;
    BandRows {
        marker_top: (height * 0.04).floor(),
        marker_bottom: (height * 0.4).round(),
        bar_top: (height * 0.48).round(),
        bar_bottom: (height * 0.94).round(),
    }
}

/// 評価の推移の帯を `columns` × `rows` セルの画像に描く．
pub fn render_band(segments: &[BandSegment], cell_pixels: CellPixels, columns: u16, rows: u16) -> Pixmap {
    let width = u32::from(columns) * u32::from(cell_pixels.width);
    let height = u32::from(rows) * u32::from(cell_pixels.height);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero band dimensions");
    pixmap.fill(color(BG, 255));
    let layout = band_rows(height);
    let count = segments.len();
    for (index, segment) in segments.iter().enumerate() {
        let (left, right) = segment_span(index, count, width);
        // 区画が広いときは右に 1 px の隙間を空けて区切りを見せる．
        let right = if right - left >= 4 { right - 1 } else { right };
        if right <= left {
            continue;
        }
        if let Some(rect) = Rect::from_ltrb(left as f32, layout.bar_top, right as f32, layout.bar_bottom) {
            pixmap.fill_rect(rect, &solid(segment.color), Transform::identity(), None);
        }
        if let Some(tint) = segment.blunder {
            let center = (left + right) as f32 / 2.0;
            let marker_height = layout.marker_bottom - layout.marker_top;
            let half = (marker_height * 0.6).max(3.0);
            let mut builder = PathBuilder::new();
            builder.move_to(center, layout.marker_top);
            builder.line_to(center + half, layout.marker_bottom);
            builder.line_to(center - half, layout.marker_bottom);
            builder.close();
            if let Some(path) = builder.finish() {
                let mut paint = solid(tint);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
    pixmap
}

fn color(rgb: Rgb, alpha: u8) -> Color {
    Color::from_rgba8(rgb.0, rgb.1, rgb.2, alpha)
}

fn solid(rgb: Rgb) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: false,
        ..Paint::default()
    };
    paint.set_color(color(rgb, 255));
    paint
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ResultImageKey {
    Mini {
        scene: MiniScene,
        cell_pixels: CellPixels,
        columns: u16,
        rows: u16,
    },
    Band {
        segments: Vec<BandSegment>,
        cell_pixels: CellPixels,
        columns: u16,
        rows: u16,
    },
}

/// 結果画面の画像と protocol のキャッシュ（[`ImageCache`] を縮図と帯で共有する）．
pub struct ResultImageCache {
    images: ImageCache<ResultImageKey>,
}

impl Default for ResultImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ResultImageCache {
    pub fn new() -> Self {
        Self {
            images: ImageCache::new(CACHE_LIMIT),
        }
    }

    /// これまでに画像と protocol を作った回数．
    pub fn build_count(&self) -> usize {
        self.images.build_count()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    pub fn clear(&mut self) {
        self.images.clear();
    }

    /// 最終局面の縮図の protocol．
    pub fn mini_protocol(&mut self, detection: &GraphicsDetection, scene: &MiniScene, columns: u16, rows: u16) -> Option<&Protocol> {
        let cell_pixels = self.images.prepare(detection)?.cell_pixels;
        let key = ResultImageKey::Mini {
            scene: scene.clone(),
            cell_pixels,
            columns,
            rows,
        };
        self.images
            .get_or_build(key, Size::new(columns, rows), || render_mini(scene, cell_pixels, columns, rows))
    }

    /// 評価の推移の帯の protocol．
    pub fn band_protocol(&mut self, detection: &GraphicsDetection, segments: &[BandSegment], columns: u16, rows: u16) -> Option<&Protocol> {
        let cell_pixels = self.images.prepare(detection)?.cell_pixels;
        let key = ResultImageKey::Band {
            segments: segments.to_vec(),
            cell_pixels,
            columns,
            rows,
        };
        self.images
            .get_or_build(key, Size::new(columns, rows), || render_band(segments, cell_pixels, columns, rows))
    }
}
