//! 全解析の表と，値の定義を使わない別の実装（総当たり）との一致．

use std::collections::HashMap;
use std::time::Instant;

use rs_dots_and_boxes::ai::Rng;
use rs_dots_and_boxes::game::{BoardSize, Geometry};
use rs_dots_and_boxes::solver::{self, Table};

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

/// 定義どおりの総当たり: 得点と手番を明示的に持ち，先手の最終得点差（先手 − 後手）を先手は最大化・後手は最小化する．
/// 鍵は (辺の集合, 先手の得点, 後手の得点, 先手の手番か) のメモ付き．«値が辺の集合だけで決まる» 性質は使わない．
struct Brute<'a> {
    geometry: &'a Geometry,
    full: u64,
    memo: HashMap<(u64, u8, u8, bool), i32>,
}

impl<'a> Brute<'a> {
    fn new(geometry: &'a Geometry) -> Self {
        Self {
            geometry,
            full: geometry.size.full_mask(),
            memo: HashMap::new(),
        }
    }

    fn final_diff(&mut self, drawn: u64, first: u8, second: u8, first_to_move: bool) -> i32 {
        if drawn == self.full {
            return i32::from(first) - i32::from(second);
        }
        let key = (drawn, first, second, first_to_move);
        if let Some(&value) = self.memo.get(&key) {
            return value;
        }
        let mut best: Option<i32> = None;
        for edge in 0..self.geometry.size.edges() {
            if drawn & (1 << edge) != 0 {
                continue;
            }
            let closed = self.geometry.closes(drawn, edge);
            let (a, b) = if first_to_move {
                (first + closed, second)
            } else {
                (first, second + closed)
            };
            let next_first = if closed > 0 { first_to_move } else { !first_to_move };
            let value = self.final_diff(drawn | (1 << edge), a, b, next_first);
            best = Some(match best {
                None => value,
                Some(current) if first_to_move => current.max(value),
                Some(current) => current.min(value),
            });
        }
        let best = best.unwrap();
        self.memo.insert(key, best);
        best
    }
}

/// メモ化なしの素朴な再帰（手番の側の最終得点差を最大化）．空きの辺が少ない局面だけで使う．
fn naive(geometry: &Geometry, drawn: u64, mover_minus_other: i32) -> i32 {
    let full = geometry.size.full_mask();
    if drawn == full {
        return mover_minus_other;
    }
    let mut best = i32::MIN;
    for edge in 0..geometry.size.edges() {
        if drawn & (1 << edge) != 0 {
            continue;
        }
        let closed = i32::from(geometry.closes(drawn, edge));
        let value = if closed > 0 {
            naive(geometry, drawn | (1 << edge), mover_minus_other + closed)
        } else {
            -naive(geometry, drawn | (1 << edge), -mover_minus_other)
        };
        best = best.max(value);
    }
    best
}

fn closed_boxes(geometry: &Geometry, drawn: u64) -> u8 {
    geometry.box_masks.iter().filter(|&&mask| drawn & mask == mask).count() as u8
}

#[test]
fn table_matches_explicit_minimax_on_every_position_of_small_boards() {
    for board in [size(2, 2), size(3, 2), size(2, 3)] {
        let table = Table::build(board).unwrap();
        let geometry = Geometry::new(board);
        let mut brute = Brute::new(&geometry);
        let full = board.full_mask();
        for drawn in 0..=full {
            let closed = closed_boxes(&geometry, drawn);
            // これまでの得点の分け方と手番を変えても，«最終の得点差 − これまでの得点差» は表の値と一致する．
            for (first, second) in [(closed, 0), (0, closed), (closed / 2, closed - closed / 2)] {
                for first_to_move in [true, false] {
                    let final_first = brute.final_diff(drawn, first, second, first_to_move);
                    let current_first = i32::from(first) - i32::from(second);
                    let remaining_for_mover = if first_to_move {
                        final_first - current_first
                    } else {
                        -(final_first - current_first)
                    };
                    assert_eq!(table.value(drawn), remaining_for_mover, "{board:?} drawn={drawn:#x}");
                }
            }
            // 手ごとの値も一致する．
            for edge in 0..board.edges() {
                if drawn & (1 << edge) != 0 {
                    continue;
                }
                let closed_now = geometry.closes(drawn, edge);
                let next = drawn | (1 << edge);
                let after = brute.final_diff(next, closed + closed_now, 0, closed_now > 0);
                // 指した側（先手）の最終の得点差 − 指す前の得点差．
                let mover_remaining = after - i32::from(closed);
                assert_eq!(table.move_value(drawn, edge), mover_remaining, "{board:?} drawn={drawn:#x} edge={edge}");
            }
        }
    }
}

#[test]
fn table_matches_unmemoised_recursion_near_the_end() {
    let mut rng = Rng::from_seed(7);
    for board in [size(2, 2), size(3, 2), size(2, 3), size(4, 2)] {
        let table = solver::table(board).unwrap();
        let geometry = Geometry::new(board);
        let edges = board.edges();
        for _ in 0..150 {
            // 空きの辺を 8 本残した乱数の局面．
            let mut drawn = 0_u64;
            while (edges as u32 - drawn.count_ones()) > 8 {
                drawn |= 1 << rng.range(0, edges - 1);
            }
            assert_eq!(table.value(drawn), naive(&geometry, drawn, 0), "{board:?} drawn={drawn:#x}");
        }
    }
    // 2×2 は空き 8 本以下の全局面．
    let board = size(2, 2);
    let table = solver::table(board).unwrap();
    let geometry = Geometry::new(board);
    for drawn in 0..=board.full_mask() {
        if board.edges() as u32 - drawn.count_ones() <= 8 {
            assert_eq!(table.value(drawn), naive(&geometry, drawn, 0), "drawn={drawn:#x}");
        }
    }
}

#[test]
fn initial_values_match_the_design_and_barker_korf() {
    // 2×2 は先手の 2 点差（3–1），3×2・2×3 は後手の 2 点差（4–2），4×2・2×4 は先手の 2 点差（5–3）．
    for (cols, rows, expected) in [(2, 2, 2), (3, 2, -2), (2, 3, -2), (4, 2, 2), (2, 4, 2)] {
        let table = solver::table(size(cols, rows)).unwrap();
        assert_eq!(table.value(0), expected, "{cols}x{rows}");
    }
}

#[test]
fn three_by_three_is_a_three_box_win_for_the_second_player() {
    // Barker & Korf (2012): 3×3 は後手の 3 箱差の勝ち．
    let started = Instant::now();
    let table = solver::table(size(3, 3)).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(table.value(0), -3);
    assert_eq!(table.len(), 1 << 24);
    println!("3x3 table: {elapsed:?}");
}

#[test]
fn values_move_in_steps_of_two() {
    // 最終の得点差 m は m ≡ N (mod 2)．残りの箱の得点差も残りの箱の数と偶奇がそろう．
    for board in [size(2, 2), size(3, 2), size(4, 2)] {
        let table = solver::table(board).unwrap();
        let geometry = Geometry::new(board);
        for drawn in 0..=board.full_mask() {
            let remaining = board.boxes() as i32 - i32::from(closed_boxes(&geometry, drawn));
            assert_eq!((table.value(drawn) - remaining).rem_euclid(2), 0, "{board:?} {drawn:#x}");
            assert!(table.value(drawn).abs() <= remaining);
        }
    }
}

#[test]
fn larger_boards_are_not_solved() {
    for (cols, rows) in [(5, 2), (2, 5), (4, 3), (3, 4), (5, 5)] {
        assert!(!size(cols, rows).solvable());
        assert!(solver::table(size(cols, rows)).is_none());
    }
    for (cols, rows) in [(2, 2), (3, 2), (2, 3), (4, 2), (2, 4), (3, 3)] {
        assert!(size(cols, rows).solvable());
    }
}

#[test]
#[ignore = "timing; meaningful in release"]
fn three_by_three_solve_time() {
    let started = Instant::now();
    let table = Table::build(size(3, 3)).unwrap();
    let elapsed = started.elapsed();
    println!("3x3 full solve: {elapsed:?} (V = {})", table.value(0));
    if !cfg!(debug_assertions) {
        assert!(elapsed.as_secs_f64() < 1.5, "{elapsed:?}");
    }
}
