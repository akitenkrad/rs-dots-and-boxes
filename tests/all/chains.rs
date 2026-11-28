//! 鎖・ループ・取れる箱の列挙と，長い鎖の規則のパリティ．

use rs_dots_and_boxes::chains::{self, Parity};
use rs_dots_and_boxes::game::{BoardSize, Geometry, parse_edge};

fn drawn(board: BoardSize, names: &[&str]) -> u64 {
    names.iter().fold(0, |bits, name| bits | (1 << parse_edge(name, board).unwrap()))
}

#[test]
fn empty_board_has_no_chains() {
    let board = BoardSize::new(3, 3).unwrap();
    let summary = chains::analyze(&Geometry::new(board), 0);
    assert_eq!(summary.capturable, 0);
    assert!(summary.chains.is_empty() && summary.loops.is_empty());
    assert_eq!(summary.open_boxes, 9);
    assert!(!summary.is_simple_loony());
}

#[test]
fn chains_loops_and_capturable_boxes_are_listed() {
    // 2×2 の外周をすべて引くと，4 箱のループになる．
    let board = BoardSize::new(2, 2).unwrap();
    let geometry = Geometry::new(board);
    let outer = ["a1-b1", "b1-c1", "a3-b3", "b3-c3", "a1-a2", "a2-a3", "c1-c2", "c2-c3"];
    let summary = chains::analyze(&geometry, drawn(board, &outer));
    assert_eq!(summary.loops, vec![4]);
    assert!(summary.chains.is_empty());
    assert!(summary.is_simple_loony());
    // ループは長い鎖に数えない．
    assert_eq!(summary.long_chains(), 0);
    // 真ん中の横の辺を 1 本足すと，上下の箱が取れる（価数 1）．
    let mut opened = outer.to_vec();
    opened.push("a2-b2");
    let summary = chains::analyze(&geometry, drawn(board, &opened));
    assert_eq!(summary.capturable, 2);
    assert_eq!(summary.chains, vec![2]);

    // 3×1 の帯（3×3 の上の段）: 上の辺と段の下の辺を引くと 3 箱の長い鎖．
    let board = BoardSize::new(3, 3).unwrap();
    let geometry = Geometry::new(board);
    let row = ["a1-b1", "b1-c1", "c1-d1", "a2-b2", "b2-c2", "c2-d2"];
    let summary = chains::analyze(&geometry, drawn(board, &row));
    assert_eq!(summary.chains, vec![3]);
    assert_eq!(summary.long_chains(), 1);
    assert_eq!(summary.short_chains(), 0);
    assert_eq!(summary.capturable, 0);
}

#[test]
fn parity_follows_the_long_chain_rule() {
    // 3×3 は点が 16．長い鎖 0 本で 16（偶数）→ 先手に有利．1 本で 17（奇数）→ 後手．
    let board = BoardSize::new(3, 3).unwrap();
    let parity = Parity::new(board, 0);
    assert_eq!((parity.dots, parity.total), (16, 16));
    assert!(parity.is_even() && parity.favours_first());
    let parity = Parity::new(board, 1);
    assert_eq!(parity.total, 17);
    assert!(!parity.favours_first());
    // 5×5 は点が 36．
    assert_eq!(Parity::new(BoardSize::new(5, 5).unwrap(), 2).total, 38);
}

#[test]
fn simple_loony_values_follow_the_control_rule() {
    // 長い鎖 1 本だけ: 開ける側は全部渡す．
    assert_eq!(chains::simple_loony_value(&[3], &[]), -3);
    // 長い鎖 2 本: 制御を握った側は 1 本目の最後の 2 箱を渡し，2 本目を全部取る．
    assert_eq!(chains::simple_loony_value(&[3, 3], &[]), -(3 - 4 + 3));
    // 短い鎖 1 箱と長い鎖 3 箱: 1 箱を先に渡して，相手に長い鎖を開けさせる．
    assert_eq!(chains::simple_loony_value(&[1, 3], &[]), 2);
    // 4 箱のループ 1 つ: 開ける側は 4 箱を渡す．
    assert_eq!(chains::simple_loony_value(&[], &[4]), -4);
    assert_eq!(chains::simple_loony_value(&[], &[]), 0);
}
