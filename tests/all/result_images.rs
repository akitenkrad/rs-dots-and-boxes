//! 結果画面の画像の画素: 縮図の箱の色，帯の区画の色が値どおり，悪手の区画の上に指した側の色の三角，
//! 画像の大きさ＝セル数 × 1 セルの画素数，長い対局の切り詰め，キャッシュの使い回し．

use std::path::PathBuf;

use rs_dots_and_boxes::ai::{self, Difficulty, Rng};
use rs_dots_and_boxes::analysis::{Standing, TrailPoint, evaluation_trail};
use rs_dots_and_boxes::game::{BoardSize, Game, Side};
use rs_dots_and_boxes::graphics::{CellPixels, GraphicsDetection, GraphicsMode, GraphicsReason};
use rs_dots_and_boxes::record::Record;
use rs_dots_and_boxes::ui::result_image::{
    BAND_ROWS, BandSegment, MINI_COLUMNS, MINI_ROWS, MiniGeometry, MiniScene, NEUTRAL, ResultImageCache, band_rows, band_segments, band_window,
    render_band, render_mini, segment_span, side_rgb, standing_color,
};
use term_graphics::image_cache::pixmap_to_image;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

use super::analysis::{random_game, sample};

type Rgb = (u8, u8, u8);

const CELL: CellPixels = CellPixels::new(9, 20);
const CELLS: [CellPixels; 4] = [CELL, CellPixels::new(8, 16), CellPixels::new(10, 21), CellPixels::new(7, 15)];
/// 帯の幅（セル）: 90×26 の結果の枠の内側．
const BAND_COLUMNS: u16 = 26;

fn rgb_at(pixmap: &Pixmap, x: u32, y: u32) -> Rgb {
    let pixel = pixmap.pixel(x, y).expect("pixel inside the image");
    (pixel.red(), pixel.green(), pixel.blue())
}

fn final_game(record: &Record) -> Game {
    record.game_at(record.moves.len()).unwrap()
}

/// 3×3 で両方の側が悪手を指す対局（4 手に 1 手は乱択，残りは Easy．種は両方の側に悪手が出る最初のもの）．
pub(crate) fn blunder_game() -> Record {
    let size = BoardSize::new(3, 3).unwrap();
    for seed in 1.. {
        let mut rng = Rng::from_seed(seed);
        let mut game = Game::new(size, Side::Human);
        while !game.is_over() {
            let legal = game.legal_moves();
            let edge = if rng.chance(25) {
                legal[rng.range(0, legal.len() - 1)]
            } else {
                ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap()
            };
            game.play(edge).unwrap();
        }
        let record = Record {
            size,
            first: Side::Human,
            names: [None, None],
            moves: game.history.iter().map(|step| step.edge).collect(),
        };
        let points = evaluation_trail(size, Side::Human, &record.moves, Side::Human);
        let both = [Side::Human, Side::Cpu]
            .iter()
            .all(|&side| points.iter().any(|point| point.blunder && point.mover == side));
        if both {
            return record;
        }
    }
    unreachable!()
}

#[test]
fn image_sizes_are_cells_times_cell_pixels() {
    let game = final_game(&sample("perfect-3x3"));
    let scene = MiniScene::final_position(&game);
    let segments = vec![
        BandSegment {
            color: NEUTRAL,
            blunder: None
        };
        24
    ];
    for cell in CELLS {
        for (columns, rows) in [(MINI_COLUMNS, MINI_ROWS), (MINI_COLUMNS, 3), (10, 6)] {
            let mini = render_mini(&scene, cell, columns, rows);
            assert_eq!(
                (mini.width(), mini.height()),
                (u32::from(columns) * u32::from(cell.width), u32::from(rows) * u32::from(cell.height)),
                "{cell:?}"
            );
            assert_eq!(pixmap_to_image(mini).dimensions().0, u32::from(columns) * u32::from(cell.width));
        }
        for columns in [BAND_COLUMNS, 25, 10] {
            let band = render_band(&segments, cell, columns, BAND_ROWS);
            assert_eq!(
                (band.width(), band.height()),
                (u32::from(columns) * u32::from(cell.width), u32::from(BAND_ROWS) * u32::from(cell.height)),
                "{cell:?}"
            );
        }
    }
}

#[test]
fn mini_boxes_have_the_colour_of_their_owner() {
    for name in ["perfect-3x3", "small-2x2", "standard-5x5", "unfinished"] {
        let game = final_game(&sample(name));
        let scene = MiniScene::final_position(&game);
        for cell in CELLS {
            let pixmap = render_mini(&scene, cell, MINI_COLUMNS, MINI_ROWS);
            let geometry = MiniGeometry::new(game.size, cell, MINI_COLUMNS, MINI_ROWS);
            for index in 0..game.size.boxes() {
                let (x, y) = geometry.box_center(game.size, index);
                let rgb = rgb_at(&pixmap, x as u32, y as u32);
                match game.owner(index) {
                    Some(side) => assert_eq!(rgb, side_rgb(side), "{name} {cell:?} box {index}"),
                    None => assert!(rgb != side_rgb(Side::Human) && rgb != side_rgb(Side::Cpu), "{name} {cell:?} box {index}"),
                }
            }
        }
    }
    // 両方の色が出る（perfect-3x3 は あなた 3・CPU 6）．
    let scene = MiniScene::final_position(&final_game(&sample("perfect-3x3")));
    let pixmap = render_mini(&scene, CELL, MINI_COLUMNS, MINI_ROWS);
    let count = |rgb: Rgb| pixmap.pixels().iter().filter(|p| (p.red(), p.green(), p.blue()) == rgb).count();
    assert!(count(side_rgb(Side::Cpu)) > count(side_rgb(Side::Human)));
    assert!(count(side_rgb(Side::Human)) > 0);
}

fn segment_bar_color(pixmap: &Pixmap, index: usize, count: usize) -> Rgb {
    let (left, right) = segment_span(index, count, pixmap.width());
    let rows = band_rows(pixmap.height());
    rgb_at(pixmap, (left + right) / 2, ((rows.bar_top + rows.bar_bottom) / 2.0) as u32)
}

/// 区画の上（三角の帯）に `rgb` の画素があるか．
fn marker_has(pixmap: &Pixmap, index: usize, count: usize, rgb: Rgb) -> bool {
    let (left, right) = segment_span(index, count, pixmap.width());
    let rows = band_rows(pixmap.height());
    let center = (left + right) / 2;
    (rows.marker_top as u32..rows.marker_bottom as u32).any(|y| rgb_at(pixmap, center, y) == rgb)
}

#[test]
fn band_segments_have_the_colour_of_their_value_and_blunders_carry_the_mover_colour() {
    let record = blunder_game();
    for perspective in [Side::Human, Side::Cpu] {
        let points = evaluation_trail(record.size, record.first, &record.moves, perspective);
        let segments = band_segments(&points, perspective);
        let pixmap = render_band(&segments, CELL, BAND_COLUMNS, BAND_ROWS);
        let count = points.len();
        for (index, point) in points.iter().enumerate() {
            let expected = match point.standing {
                Standing::Ahead => side_rgb(perspective),
                Standing::Even => NEUTRAL,
                Standing::Behind => side_rgb(perspective.other()),
            };
            assert_eq!(segment_bar_color(&pixmap, index, count), expected, "{perspective:?} move {}", index + 1);
            assert_eq!(standing_color(point.standing, perspective), expected);
            let mover = side_rgb(point.mover);
            assert_eq!(
                marker_has(&pixmap, index, count, mover),
                point.blunder,
                "{perspective:?} move {}",
                index + 1
            );
        }
        assert!(points.iter().any(|point| point.blunder && point.mover == Side::Human));
        assert!(points.iter().any(|point| point.blunder && point.mover == Side::Cpu));
    }
}

#[test]
fn band_of_a_won_game_is_in_the_winner_colour_at_the_end() {
    // perfect-3x3 は後手（CPU）の 3 箱差の勝ち: 先手（あなた）から見ると全区画が負け（CPU の赤）．
    let record = sample("perfect-3x3");
    let points: Vec<TrailPoint> = evaluation_trail(record.size, record.first, &record.moves, Side::Human);
    let pixmap = render_band(&band_segments(&points, Side::Human), CELL, BAND_COLUMNS, BAND_ROWS);
    for index in 0..points.len() {
        assert_eq!(segment_bar_color(&pixmap, index, points.len()), side_rgb(Side::Cpu));
        assert!(!marker_has(&pixmap, index, points.len(), side_rgb(Side::Human)));
        assert!(!marker_has(&pixmap, index, points.len(), side_rgb(Side::Cpu)));
    }
}

#[test]
fn long_trails_fit_or_keep_the_last_half_width_moves_with_an_ellipsis() {
    // 60 手（5×5）は 26 セル × 9 画素に 1 区画 2 画素以上で収まる．
    assert_eq!(
        band_window(60, BAND_COLUMNS, CELL),
        rs_dots_and_boxes::ui::result_image::BandWindow {
            ellipsis: false,
            start: 0,
            columns: BAND_COLUMNS
        }
    );
    // 細いセル・狭い帯では最後の «帯の幅 ÷ 2» 手だけ．
    let narrow = CellPixels::new(4, 10);
    let window = band_window(60, 12, narrow);
    assert!(window.ellipsis);
    assert_eq!(window.columns, 11);
    assert_eq!(window.start, 60 - 11 * 4 / 2);
}

#[test]
fn cache_reuses_the_same_images() {
    let detection = GraphicsDetection {
        mode: GraphicsMode::Kitty,
        cell_pixels: Some(CELL),
        reason: GraphicsReason::QueryUnavailable,
    };
    let game = final_game(&sample("perfect-3x3"));
    let scene = MiniScene::final_position(&game);
    let record = sample("perfect-3x3");
    let segments = band_segments(&evaluation_trail(record.size, record.first, &record.moves, Side::Human), Side::Human);
    let mut cache = ResultImageCache::new();
    for _ in 0..3 {
        assert!(cache.mini_protocol(&detection, &scene, MINI_COLUMNS, MINI_ROWS).is_some());
        assert!(cache.band_protocol(&detection, &segments, BAND_COLUMNS, BAND_ROWS).is_some());
    }
    assert_eq!(cache.build_count(), 2);
    let off = GraphicsDetection::default();
    assert!(cache.mini_protocol(&off, &scene, MINI_COLUMNS, MINI_ROWS).is_none());
}

/// 結果画面の画像を PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
/// 結果の枠の中と同じ並び（縮図は内側の左端，帯は縮図の下）にまとめた 1 枚を書く．
#[test]
#[ignore = "writes PNG files for visual inspection when UI_IMAGE_PNG_DIR is set"]
fn result_image_png_export() {
    let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
        println!("UI_IMAGE_PNG_DIR is not set; nothing written");
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let records = [
        ("3x3", sample("perfect-3x3")),
        ("5x5", sample("standard-5x5")),
        ("blunders", blunder_game()),
        ("random5x5", random_game(1)),
    ];
    for (name, record) in records {
        let game = final_game(&record);
        let perspective = record.first;
        let points = evaluation_trail(record.size, record.first, &record.moves, perspective);
        let blunders = points.iter().filter(|point| point.blunder).count();
        println!("{name}: {} moves, {blunders} blunders", points.len());
        let mini = render_mini(&MiniScene::final_position(&game), CELL, MINI_COLUMNS, MINI_ROWS);
        let band = render_band(&band_segments(&points, perspective), CELL, BAND_COLUMNS, BAND_ROWS);
        let mut sheet = Pixmap::new(u32::from(BAND_COLUMNS) * u32::from(CELL.width), 8 * u32::from(CELL.height)).unwrap();
        sheet.fill(tiny_skia::Color::from_rgba8(16, 16, 26, 255));
        let paint = PixmapPaint::default();
        sheet.draw_pixmap(0, 0, mini.as_ref(), &paint, Transform::identity(), None);
        sheet.draw_pixmap(0, 6 * i32::from(CELL.height), band.as_ref(), &paint, Transform::identity(), None);
        let path = dir.join(format!("result_{name}_9x20.png"));
        pixmap_to_image(sheet).save(&path).unwrap();
        println!("wrote {}", path.display());
    }
}
