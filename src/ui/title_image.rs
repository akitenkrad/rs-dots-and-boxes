//! タイトルロゴを 1 枚の画像に描き，端末の画像プロトコルで置く．
//!
//! «DOTS AND BOXES» を内蔵の線画フォント（[`term_graphics::strokes`]）で描き，左右に点と辺で囲んだ箱
//! （左はあなたの青，右は CPU の赤）を添える．«DOTS» は青，«AND» は灰色，«BOXES» は赤．
//! 線の端は丸め，太い半透明の線を下に重ねて外側に弱い光を出す．画像は動かさない（送り直さないため）．
//! 画像の領域は文字のロゴ（`draw_title` の 3 行）と同じ行に置き，横は中央にそろえる．
//! 幅は領域に合わせて [`MIN_LOGO_COLUMNS`]〜[`MAX_LOGO_COLUMNS`] セル．入りきらないときは文字のロゴで描く．
//! [`TitleImageCache`] は «1 セルの画素数＋セル数» を鍵に，画像と protocol を作り直さずに使い回す．

use ratatui::layout::{Rect, Size};
use ratatui_image::protocol::Protocol;
use term_graphics::image_cache::ImageCache;
use term_graphics::strokes::{TextStyle, draw_glyph, glyph, glyph_aspect};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::{BG, BLUE, BLUE_BOX, EDGE, RED, RED_BOX, Rgb, TEXT};

/// ロゴの画像の高さ（セル）．文字のロゴの 3 行と同じ．
pub const LOGO_ROWS: u16 = 3;
/// ロゴの画像の幅の上限と下限（セル）．
pub const MAX_LOGO_COLUMNS: u16 = 66;
pub const MIN_LOGO_COLUMNS: u16 = 44;
/// ロゴの文字列．
pub const LOGO_TEXT: &str = "DOTS AND BOXES";

/// 字と字の間の空き（字の高さに対する比）．
const LETTER_GAP: f32 = 0.28;
/// 語と語の間に足す空き（字の高さに対する比．字の間の空きに加える）．
const WORD_GAP: f32 = 0.42;
/// 飾りの箱の一辺と，箱と字の間の空き（字の高さに対する比）．
const BOX_SIDE: f32 = 1.0;
const BOX_GAP: f32 = 0.6;
/// 字の高さの上限（画像の高さに対する比）．
const FILL: f32 = 0.62;
/// 線の太さ（字の高さに対する比）と最小値（画素）．
const STROKE: f32 = 0.12;
const MIN_STROKE: f32 = 2.0;
/// 光の線の太さ（本体の線の太さに対する倍率）と不透明度．
const GLOW_FACTOR: f32 = 2.6;
const GLOW_ALPHA: u8 = 56;

/// 置いた 1 字（字形の箱と線の太さ）．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub character: char,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub stroke: f32,
    pub color: Rgb,
}

impl PlacedGlyph {
    /// 光を含めた，この字が画素を描きうる範囲 `(left, top, right, bottom)`（画素）．
    pub fn ink_box(&self) -> (f32, f32, f32, f32) {
        let reach = glow_reach(self.stroke);
        (
            self.left - reach,
            self.top - reach,
            self.left + self.width + reach,
            self.top + self.height + reach,
        )
    }
}

/// 飾りの箱（左上と一辺，塗りと縁の色．画素）．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedBox {
    pub left: f32,
    pub top: f32,
    pub side: f32,
    pub fill: Rgb,
    pub rim: Rgb,
}

/// ロゴの配置．
#[derive(Clone, Debug, PartialEq)]
pub struct LogoLayout {
    pub glyphs: Vec<PlacedGlyph>,
    pub boxes: [PlacedBox; 2],
}

/// 字形の箱から光の外縁（アンチエイリアスの 1 画素を含む）までの距離．
fn glow_reach(stroke: f32) -> f32 {
    stroke * GLOW_FACTOR / 2.0 + 1.0
}

/// 字の色: «DOTS» は青，«AND» は灰色，«BOXES» は赤．
fn word_color(word: usize) -> Rgb {
    match word {
        0 => BLUE,
        1 => EDGE,
        _ => RED,
    }
}

/// ロゴの画像の大きさ（画素）．
pub fn logo_pixel_size(cell_pixels: crate::graphics::CellPixels, columns: u16, rows: u16) -> (u32, u32) {
    (
        u32::from(columns) * u32::from(cell_pixels.width),
        u32::from(rows) * u32::from(cell_pixels.height),
    )
}

/// 文字のロゴの 3 行（`logo`）の中で，ロゴの画像を置く領域．中央に置く．
/// 入りきらないときは `None`（文字のロゴで描く）．
pub fn logo_area(logo: Rect) -> Option<Rect> {
    let columns = logo.width.saturating_sub(4).min(MAX_LOGO_COLUMNS);
    if columns < MIN_LOGO_COLUMNS || logo.height < LOGO_ROWS {
        return None;
    }
    Some(Rect::new(logo.x + (logo.width - columns) / 2, logo.y, columns, LOGO_ROWS))
}

/// 字の高さを 1 としたときの行の幅（飾りの箱を含む）．
fn row_units() -> f32 {
    let letters: Vec<char> = LOGO_TEXT.chars().filter(|c| *c != ' ').collect();
    let words = LOGO_TEXT.split(' ').count();
    let text = letters.iter().copied().map(glyph_aspect).sum::<f32>()
        + LETTER_GAP * letters.len().saturating_sub(1) as f32
        + WORD_GAP * words.saturating_sub(1) as f32;
    text + 2.0 * (BOX_SIDE + BOX_GAP)
}

/// ロゴの全字と飾りの箱の位置．
pub fn layout_logo(cell_pixels: crate::graphics::CellPixels, columns: u16, rows: u16) -> LogoLayout {
    let (width, height) = logo_pixel_size(cell_pixels, columns, rows);
    let (width, height) = (width as f32, height as f32);
    let units = row_units();
    let mut glyph_height = (height * FILL).min(width / units);
    let stroke = (glyph_height * STROKE).max(MIN_STROKE);
    let margin = glow_reach(stroke);
    glyph_height = glyph_height.min(((width - margin * 2.0) / units).max(1.0));
    let mut x = (width - glyph_height * units) / 2.0;
    let y = (height - glyph_height) / 2.0;
    let side = glyph_height * BOX_SIDE;
    let left_box = PlacedBox {
        left: x,
        top: y,
        side,
        fill: BLUE_BOX,
        rim: BLUE,
    };
    x += glyph_height * (BOX_SIDE + BOX_GAP);
    let mut glyphs = Vec::new();
    for (word_index, word) in LOGO_TEXT.split(' ').enumerate() {
        if word_index > 0 {
            x += glyph_height * WORD_GAP;
        }
        for character in word.chars() {
            let glyph_width = glyph_height * glyph_aspect(character);
            glyphs.push(PlacedGlyph {
                character,
                left: x,
                top: y,
                width: glyph_width,
                height: glyph_height,
                stroke,
                color: word_color(word_index),
            });
            x += glyph_width + glyph_height * LETTER_GAP;
        }
    }
    x += glyph_height * (BOX_GAP - LETTER_GAP);
    let right_box = PlacedBox {
        left: x,
        top: y,
        side,
        fill: RED_BOX,
        rim: RED,
    };
    LogoLayout {
        glyphs,
        boxes: [left_box, right_box],
    }
}

fn draw_placed(pixmap: &mut Pixmap, item: &PlacedGlyph, width: f32, alpha: u8) {
    if let Some(strokes) = glyph(item.character) {
        draw_glyph(
            pixmap,
            strokes,
            item.left,
            item.top,
            item.width,
            item.height,
            TextStyle {
                height: item.height,
                width,
                color: item.color,
                alpha,
            },
        );
    }
}

fn paint(rgb: Rgb, alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(rgb.0, rgb.1, rgb.2, alpha));
    paint.anti_alias = true;
    paint
}

/// 飾りの箱: 四隅の点と 4 本の辺で囲み，中をその側の色で塗る．
fn draw_box(pixmap: &mut Pixmap, item: &PlacedBox, stroke: f32) {
    let (l, t, s) = (item.left, item.top, item.side);
    let inset = stroke * 1.6;
    if let Some(rect) = tiny_skia::Rect::from_xywh(l + inset, t + inset, s - 2.0 * inset, s - 2.0 * inset) {
        pixmap.fill_rect(rect, &paint(item.fill, 255), Transform::identity(), None);
    }
    let mut builder = PathBuilder::new();
    builder.move_to(l, t);
    builder.line_to(l + s, t);
    builder.line_to(l + s, t + s);
    builder.line_to(l, t + s);
    builder.close();
    if let Some(path) = builder.finish() {
        let glow = Stroke {
            width: stroke * GLOW_FACTOR,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint(item.rim, GLOW_ALPHA), &glow, Transform::identity(), None);
        let line = Stroke {
            width: stroke * 0.8,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint(EDGE, 255), &line, Transform::identity(), None);
    }
    for (x, y) in [(l, t), (l + s, t), (l, t + s), (l + s, t + s)] {
        if let Some(path) = PathBuilder::from_circle(x, y, stroke * 1.15) {
            pixmap.fill_path(&path, &paint(TEXT, 255), FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// ロゴを 1 枚の画像に描く．大きさは «セル数 × 1 セルの画素数» にぴったり合う．
pub fn render_logo(cell_pixels: crate::graphics::CellPixels, columns: u16, rows: u16) -> Pixmap {
    let (width, height) = logo_pixel_size(cell_pixels, columns, rows);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero logo dimensions");
    pixmap.fill(Color::from_rgba8(BG.0, BG.1, BG.2, 255));
    let layout = layout_logo(cell_pixels, columns, rows);
    // 光（太い半透明の線）を先に全部描き，その上に本体の線を重ねる．
    for item in &layout.glyphs {
        draw_placed(&mut pixmap, item, item.stroke * GLOW_FACTOR, GLOW_ALPHA);
    }
    for item in &layout.glyphs {
        draw_placed(&mut pixmap, item, item.stroke, 255);
    }
    let stroke = layout.glyphs.first().map_or(MIN_STROKE, |item| item.stroke);
    for item in &layout.boxes {
        draw_box(&mut pixmap, item, stroke);
    }
    pixmap
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TitleImageKey {
    pub cell_pixels: crate::graphics::CellPixels,
    pub columns: u16,
    pub rows: u16,
}

/// ロゴの画像と protocol のキャッシュ（[`ImageCache`] を 1 枚だけ持つ形で使う）．
///
/// ロゴは状態を持たないので，鍵が変わらない限り 1 枚を使い回す．タイトル画面に戻っても作り直さない．
pub struct TitleImageCache {
    images: ImageCache<TitleImageKey>,
}

impl Default for TitleImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleImageCache {
    pub fn new() -> Self {
        Self { images: ImageCache::new(1) }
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

    /// ロゴの protocol を返す．同じ鍵の protocol があれば作り直さない．
    pub fn protocol(&mut self, detection: &crate::graphics::GraphicsDetection, columns: u16, rows: u16) -> Option<&Protocol> {
        self.images.protocol(
            detection,
            Size::new(columns, rows),
            |cell_pixels| TitleImageKey { cell_pixels, columns, rows },
            |cell_pixels| render_logo(cell_pixels, columns, rows),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::{CellPixels, GraphicsDetection, GraphicsMode, GraphicsReason};
    use term_graphics::image_cache::pixmap_to_image;

    const CELLS: [CellPixels; 4] = [
        CellPixels::new(9, 20),
        CellPixels::new(8, 16),
        CellPixels::new(10, 21),
        CellPixels::new(7, 15),
    ];
    const WIDTHS: [u16; 3] = [MIN_LOGO_COLUMNS, 56, MAX_LOGO_COLUMNS];

    fn rgb(pixmap: &Pixmap, x: u32, y: u32) -> Rgb {
        let pixel = pixmap.pixel(x, y).unwrap();
        (pixel.red(), pixel.green(), pixel.blue())
    }

    fn inked_in(pixmap: &Pixmap, (left, top, right, bottom): (f32, f32, f32, f32)) -> usize {
        let x0 = left.max(0.0).floor() as u32;
        let x1 = (right.ceil() as u32).min(pixmap.width());
        let y0 = top.max(0.0).floor() as u32;
        let y1 = (bottom.ceil() as u32).min(pixmap.height());
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| rgb(pixmap, x, y) != BG)
            .count()
    }

    #[test]
    fn logo_size_is_cells_times_cell_pixels() {
        for cell in CELLS {
            for columns in WIDTHS {
                let pixmap = render_logo(cell, columns, LOGO_ROWS);
                assert_eq!(pixmap.width(), u32::from(columns) * u32::from(cell.width), "{cell:?}");
                assert_eq!(pixmap.height(), 3 * u32::from(cell.height), "{cell:?}");
                assert_eq!(pixmap_to_image(pixmap).dimensions(), logo_pixel_size(cell, columns, LOGO_ROWS));
            }
        }
    }

    #[test]
    fn every_letter_and_both_boxes_have_pixels_inside_the_image() {
        for cell in CELLS {
            for columns in WIDTHS {
                let (width, height) = logo_pixel_size(cell, columns, LOGO_ROWS);
                let pixmap = render_logo(cell, columns, LOGO_ROWS);
                let layout = layout_logo(cell, columns, LOGO_ROWS);
                assert_eq!(
                    layout.glyphs.iter().map(|item| item.character).collect::<String>(),
                    LOGO_TEXT.replace(' ', "")
                );
                for item in &layout.glyphs {
                    assert!(glyph(item.character).is_some(), "the stroke font lacks {}", item.character);
                    let (left, top, right, bottom) = item.ink_box();
                    assert!(left >= -0.01 && right <= width as f32 + 0.01, "{cell:?} {columns} {item:?}");
                    assert!(top >= -0.01 && bottom <= height as f32 + 0.01, "{cell:?} {columns} {item:?}");
                    let inked = inked_in(&pixmap, (item.left, item.top, item.left + item.width, item.top + item.height));
                    assert!(inked > 30, "{cell:?} {columns} letter {} drew {inked} pixels", item.character);
                    let solid = (item.top as u32..(item.top + item.height).ceil() as u32)
                        .flat_map(|y| (item.left as u32..(item.left + item.width).ceil() as u32).map(move |x| (x, y)))
                        .filter(|&(x, y)| rgb(&pixmap, x, y) == item.color)
                        .count();
                    assert!(solid > 5, "{cell:?} {columns} letter {} has {solid} solid pixels", item.character);
                }
                for pair in layout.glyphs.windows(2) {
                    assert!(pair[0].left + pair[0].width < pair[1].left, "{cell:?} {pair:?}");
                }
                // 語ごとの色．
                assert_eq!(layout.glyphs[0].color, BLUE);
                assert_eq!(layout.glyphs[4].color, EDGE);
                assert_eq!(layout.glyphs.last().unwrap().color, RED);
                for item in &layout.boxes {
                    assert!(item.left >= 0.0 && item.left + item.side <= width as f32, "{cell:?} {item:?}");
                    let (cx, cy) = (item.left + item.side / 2.0, item.top + item.side / 2.0);
                    assert_eq!(rgb(&pixmap, cx as u32, cy as u32), item.fill, "{cell:?} {item:?}");
                }
                assert_eq!(layout.boxes[0].fill, BLUE_BOX);
                assert_eq!(layout.boxes[1].fill, RED_BOX);
                assert!(layout.boxes[0].left + layout.boxes[0].side < layout.glyphs[0].ink_box().0);
                assert!(layout.glyphs.last().unwrap().ink_box().2 < layout.boxes[1].left);
                assert!(
                    layout.glyphs[0].height > f32::from(cell.height) * 1.1,
                    "{cell:?} {columns} logo is too small"
                );
            }
        }
    }

    #[test]
    fn the_logo_does_not_depend_on_time() {
        let cell = CELLS[0];
        assert_eq!(
            render_logo(cell, MAX_LOGO_COLUMNS, LOGO_ROWS).data(),
            render_logo(cell, MAX_LOGO_COLUMNS, LOGO_ROWS).data()
        );
    }

    #[test]
    fn logo_area_is_centred_on_the_text_logo_rows_and_falls_back_when_narrow() {
        assert_eq!(logo_area(Rect::new(0, 2, 90, 3)), Some(Rect::new(12, 2, 66, 3)));
        assert_eq!(logo_area(Rect::new(0, 2, 60, 3)), Some(Rect::new(2, 2, 56, 3)));
        assert_eq!(logo_area(Rect::new(0, 0, 47, 3)), None);
        assert_eq!(logo_area(Rect::new(0, 0, 48, 3)), Some(Rect::new(2, 0, 44, 3)));
        assert_eq!(logo_area(Rect::new(0, 0, 90, 2)), None);
    }

    #[test]
    fn cache_builds_once_per_key() {
        let mut detection = GraphicsDetection {
            mode: GraphicsMode::Kitty,
            cell_pixels: Some(CELLS[0]),
            reason: GraphicsReason::QueryUnavailable,
        };
        let mut cache = TitleImageCache::new();
        assert!(cache.protocol(&GraphicsDetection::default(), MAX_LOGO_COLUMNS, LOGO_ROWS).is_none());
        assert!(cache.is_empty());
        assert!(cache.protocol(&detection, MAX_LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert!(cache.protocol(&detection, MAX_LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert_eq!(cache.build_count(), 1, "the logo was rebuilt for the same key");
        detection.cell_pixels = Some(CELLS[1]);
        assert!(cache.protocol(&detection, MAX_LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert_eq!(cache.build_count(), 2);
        assert!(cache.protocol(&detection, 56, LOGO_ROWS).is_some());
        assert_eq!(cache.build_count(), 3);
    }

    /// ロゴを PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
    #[test]
    #[ignore]
    fn logo_png_export() {
        let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
            println!("UI_IMAGE_PNG_DIR is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("logo_9x20.png");
        pixmap_to_image(render_logo(CELLS[0], MAX_LOGO_COLUMNS, LOGO_ROWS)).save(&path).unwrap();
        println!("wrote {}", path.display());
    }
}
