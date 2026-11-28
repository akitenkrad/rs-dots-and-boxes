//! 深さ固定の探索が全解析の表と一致すること，捕獲の候補を絞っても値が変わらないこと，探索が決定的であること．

use rs_dots_and_boxes::ai::Rng;
use rs_dots_and_boxes::chains;
use rs_dots_and_boxes::game::{BoardSize, Geometry};
use rs_dots_and_boxes::search::{SearchLimits, best_moves, capture_candidates, search_position};
use rs_dots_and_boxes::solver;

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn random_position(rng: &mut Rng, board: BoardSize, drawn_edges: u32) -> u64 {
    let mut drawn = 0_u64;
    while drawn.count_ones() < drawn_edges {
        drawn |= 1 << rng.range(0, board.edges() - 1);
    }
    drawn
}

/// 探索の値（辺ごと）が表の値と一致する．
fn assert_search_matches_table(board: BoardSize, drawn: u64, depth: u8) {
    let table = solver::table(board).unwrap();
    let geometry = Geometry::new(board);
    let result = search_position(&geometry, drawn, true, SearchLimits::depth(depth));
    for edge in 0..board.edges() {
        if drawn & (1 << edge) != 0 {
            assert_eq!(result.values[edge], None);
            continue;
        }
        assert_eq!(
            result.values[edge],
            Some(table.move_value(drawn, edge)),
            "{board:?} drawn={drawn:#x} edge={edge}"
        );
        assert!(result.exact[edge], "{board:?} drawn={drawn:#x} edge={edge}");
    }
    if drawn != board.full_mask() {
        assert!(result.exhaustive);
        assert_eq!(result.best_value(), Some(table.value(drawn)));
    }
}

#[test]
fn full_depth_search_matches_the_table_on_every_two_by_two_position() {
    let board = size(2, 2);
    for drawn in 0..=board.full_mask() {
        assert_search_matches_table(board, drawn, board.edges() as u8);
    }
}

#[test]
fn full_depth_search_matches_the_table_on_three_by_two_and_two_by_three() {
    let mut rng = Rng::from_seed(11);
    for board in [size(3, 2), size(2, 3)] {
        assert_search_matches_table(board, 0, board.edges() as u8);
        for _ in 0..200 {
            let drawn_edges = rng.range(0, board.edges() - 1) as u32;
            let drawn = random_position(&mut rng, board, drawn_edges);
            assert_search_matches_table(board, drawn, board.edges() as u8);
        }
    }
}

#[test]
fn full_depth_search_matches_the_table_on_three_by_three_midgames() {
    // 乱数の種を固定した中盤の局面 200 個（引いた辺 8〜16 本）を，残りの辺の数の深さで．
    let board = size(3, 3);
    let mut rng = Rng::from_seed(2024);
    for _ in 0..200 {
        let drawn_edges = rng.range(8, 16) as u32;
        let drawn = random_position(&mut rng, board, drawn_edges);
        assert_search_matches_table(board, drawn, (board.edges() as u32 - drawn.count_ones()) as u8);
    }
}

#[test]
fn capture_candidates_always_contain_a_best_move() {
    // 閉じられる箱がある全ての局面で，絞った候補の中に表の最善手がある（4×2 までは全局面）．
    for board in [size(2, 2), size(3, 2), size(2, 3), size(4, 2), size(2, 4)] {
        check_capture_candidates(board, 0..=board.full_mask());
    }
}

#[test]
#[ignore = "every position of 3x3 (16.7 million); run with --ignored"]
fn capture_candidates_always_contain_a_best_move_on_three_by_three() {
    let board = size(3, 3);
    check_capture_candidates(board, 0..=board.full_mask());
}

fn check_capture_candidates(board: BoardSize, positions: impl Iterator<Item = u64>) {
    let table = solver::table(board).unwrap();
    let geometry = Geometry::new(board);
    let mut checked = 0_u64;
    for drawn in positions {
        let Some(candidates) = capture_candidates(&geometry, drawn) else {
            continue;
        };
        checked += 1;
        let best = candidates.iter().map(|&edge| table.move_value(drawn, edge)).max().unwrap();
        assert_eq!(best, table.value(drawn), "{board:?} drawn={drawn:#x} candidates={candidates:?}");
    }
    assert!(checked > 0);
}

#[test]
fn simple_loony_endgames_are_solved_exactly() {
    // 鎖とループだけの局面（全ての箱の価数が 0 か 2）では，終盤の式の値が表と一致する．
    for board in [size(2, 2), size(3, 2), size(2, 3), size(4, 2), size(2, 4)] {
        check_simple_loony(board, 0..=board.full_mask());
    }
}

#[test]
#[ignore = "every position of 3x3 (16.7 million); run with --ignored"]
fn simple_loony_endgames_are_solved_exactly_on_three_by_three() {
    let board = size(3, 3);
    check_simple_loony(board, 0..=board.full_mask());
}

fn check_simple_loony(board: BoardSize, positions: impl Iterator<Item = u64>) {
    let table = solver::table(board).unwrap();
    let geometry = Geometry::new(board);
    let mut checked = 0_u64;
    for drawn in positions {
        let simple = (0..board.boxes()).all(|index| matches!(geometry.valence(drawn, index), 0 | 2));
        if !simple || drawn == board.full_mask() {
            continue;
        }
        let summary = chains::analyze(&geometry, drawn);
        assert!(summary.is_simple_loony());
        checked += 1;
        assert_eq!(
            chains::simple_loony_value(&summary.chains, &summary.loops),
            table.value(drawn),
            "{board:?} drawn={drawn:#x} {summary:?}"
        );
    }
    assert!(checked > 0);
}

#[test]
fn fixed_depth_search_is_deterministic() {
    let board = size(5, 5);
    let geometry = Geometry::new(board);
    let mut rng = Rng::from_seed(5);
    for drawn_edges in [10, 30, 45] {
        let drawn = random_position(&mut rng, board, drawn_edges);
        let first = search_position(&geometry, drawn, true, SearchLimits::depth(3));
        let second = search_position(&geometry, drawn, true, SearchLimits::depth(3));
        assert_eq!(first, second);
        assert_eq!(first.completed_depth.min(3), first.completed_depth);
        assert!(!best_moves(&first).is_empty());
    }
}

#[test]
fn time_limited_search_returns_within_a_loose_bound() {
    let board = size(5, 5);
    let geometry = Geometry::new(board);
    let started = std::time::Instant::now();
    let result = search_position(
        &geometry,
        0,
        true,
        SearchLimits {
            max_depth: None,
            time_limit: Some(std::time::Duration::from_millis(200)),
        },
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(result.completed_depth >= 1);
    assert!(!best_moves(&result).is_empty());
}
