//! 点と箱（Dots and Boxes）の規則，辺の番号，点の表記．UI に依存しない．
//!
//! 盤の大きさは **箱の数** で «列×行» と数える．辺の番号は，横の辺を上の行から `(rows + 1) * cols` 本，
//! 続けて縦の辺を上の行から `rows * (cols + 1)` 本．引いた辺の集合は `u64` のビット集合で持つ（最大の 5×5 で 60 本）．

use std::error::Error;
use std::fmt;

use crate::i18n::{Lang, Msg};

pub const DEFAULT_COLS: usize = 3;
pub const DEFAULT_ROWS: usize = 3;
pub const MIN_COLS: usize = 2;
pub const MAX_COLS: usize = 5;
pub const MIN_ROWS: usize = 2;
pub const MAX_ROWS: usize = 5;

/// 全解析する盤の辺の数の上限（設計書 §3.2）．
pub const MAX_SOLVED_EDGES: usize = 24;

/// 盤の大きさ（箱の数）．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoardSize {
    pub cols: usize,
    pub rows: usize,
}

impl BoardSize {
    pub fn new(cols: usize, rows: usize) -> Result<Self, BoardSizeError> {
        if !(MIN_COLS..=MAX_COLS).contains(&cols) || !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
            return Err(BoardSizeError { cols, rows });
        }
        Ok(Self { cols, rows })
    }

    /// 横の辺の本数．
    pub const fn horizontal_edges(self) -> usize {
        (self.rows + 1) * self.cols
    }

    /// 辺の総数 `p = C(R+1) + R(C+1)`．
    pub const fn edges(self) -> usize {
        self.horizontal_edges() + self.rows * (self.cols + 1)
    }

    /// 箱の総数 `N = CR`．
    pub const fn boxes(self) -> usize {
        self.cols * self.rows
    }

    /// 点の総数 `D = (C+1)(R+1)`．
    pub const fn dots(self) -> usize {
        (self.cols + 1) * (self.rows + 1)
    }

    /// 全ての辺を立てたビット集合．
    pub const fn full_mask(self) -> u64 {
        if self.edges() == 64 { u64::MAX } else { (1_u64 << self.edges()) - 1 }
    }

    /// 全解析の対象か（辺が [`MAX_SOLVED_EDGES`] 本以下）．
    pub const fn solvable(self) -> bool {
        self.edges() <= MAX_SOLVED_EDGES
    }

    /// 横の辺 `(row, col)`（`row` は 0..=rows，`col` は 0..cols）の番号．
    pub const fn horizontal(self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }

    /// 縦の辺 `(row, col)`（`row` は 0..rows，`col` は 0..=cols）の番号．
    pub const fn vertical(self, row: usize, col: usize) -> usize {
        self.horizontal_edges() + row * (self.cols + 1) + col
    }

    /// 辺の向きと位置．
    pub fn edge(self, edge: usize) -> Edge {
        let horizontal = self.horizontal_edges();
        if edge < horizontal {
            Edge::Horizontal {
                row: edge / self.cols,
                col: edge % self.cols,
            }
        } else {
            let index = edge - horizontal;
            Edge::Vertical {
                row: index / (self.cols + 1),
                col: index % (self.cols + 1),
            }
        }
    }

    /// 箱 `(row, col)` の 4 辺（上・下・左・右）．
    pub const fn box_edges(self, row: usize, col: usize) -> [usize; 4] {
        [
            self.horizontal(row, col),
            self.horizontal(row + 1, col),
            self.vertical(row, col),
            self.vertical(row, col + 1),
        ]
    }

    /// 箱の番号 `row * cols + col`．
    pub const fn box_index(self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }
}

impl Default for BoardSize {
    fn default() -> Self {
        Self {
            cols: DEFAULT_COLS,
            rows: DEFAULT_ROWS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardSizeError {
    pub cols: usize,
    pub rows: usize,
}

impl fmt::Display for BoardSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "board size must be {MIN_COLS}..={MAX_COLS} columns and {MIN_ROWS}..={MAX_ROWS} rows of boxes (got {}x{})",
            self.cols, self.rows
        )
    }
}

impl Error for BoardSizeError {}

/// 辺の向きと位置．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// 点 `(col, row)` と `(col + 1, row)` を結ぶ辺．
    Horizontal { row: usize, col: usize },
    /// 点 `(col, row)` と `(col, row + 1)` を結ぶ辺．
    Vertical { row: usize, col: usize },
}

/// 盤の形から決まる表（箱ごとの 4 辺のマスク，辺ごとの隣の箱）．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub size: BoardSize,
    /// 箱ごとの 4 辺のマスク．
    pub box_masks: Vec<u64>,
    /// 辺ごとの隣の箱（1〜2 個）．2 個目が無いときは `None`．
    pub edge_boxes: Vec<[Option<u8>; 2]>,
}

impl Geometry {
    pub fn new(size: BoardSize) -> Self {
        let mut box_masks = Vec::with_capacity(size.boxes());
        let mut edge_boxes = vec![[None, None]; size.edges()];
        for row in 0..size.rows {
            for col in 0..size.cols {
                let index = size.box_index(row, col) as u8;
                let mut mask = 0;
                for edge in size.box_edges(row, col) {
                    mask |= 1_u64 << edge;
                    let slot = &mut edge_boxes[edge];
                    if slot[0].is_none() {
                        slot[0] = Some(index);
                    } else {
                        slot[1] = Some(index);
                    }
                }
                box_masks.push(mask);
            }
        }
        Self { size, box_masks, edge_boxes }
    }

    /// 辺 `edge` の隣の箱．
    pub fn boxes_of(&self, edge: usize) -> impl Iterator<Item = usize> + '_ {
        self.edge_boxes[edge].iter().flatten().map(|&index| usize::from(index))
    }

    /// `drawn` に辺 `edge` を足したときに閉じる箱の数（0〜2）．
    pub fn closes(&self, drawn: u64, edge: usize) -> u8 {
        let next = drawn | (1_u64 << edge);
        self.boxes_of(edge)
            .filter(|&index| next & self.box_masks[index] == self.box_masks[index])
            .count() as u8
    }

    /// 箱の価数（引かれていない辺の数）．
    pub fn valence(&self, drawn: u64, index: usize) -> u32 {
        (self.box_masks[index] & !drawn).count_ones()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Human,
    Cpu,
}

impl Side {
    pub const fn other(self) -> Self {
        match self {
            Self::Human => Self::Cpu,
            Self::Cpu => Self::Human,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Human => lang.default_human_name(),
            Self::Cpu => lang.default_cpu_name(),
        }
    }

    /// 配色の名前（あなたは青，CPU は赤）．
    pub fn color_label(self, lang: Lang) -> &'static str {
        match self {
            Self::Human => Msg::Blue.text(lang),
            Self::Cpu => Msg::Red.text(lang),
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Human => 0,
            Self::Cpu => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Win(Side),
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    OutOfRange,
    AlreadyDrawn,
    GameOver,
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfRange => "edge is out of range",
            Self::AlreadyDrawn => "edge is already drawn",
            Self::GameOver => "game is already over",
        })
    }
}

impl Error for MoveError {}

/// 1 手（辺 1 本）．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub side: Side,
    pub edge: usize,
    /// この辺で閉じた箱の数（0〜2）．
    pub closed: u8,
}

/// 進行中または終局済みの対局．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub size: BoardSize,
    pub geometry: Geometry,
    pub first: Side,
    pub to_move: Side,
    pub history: Vec<Move>,
    drawn: u64,
    owners: Vec<Option<Side>>,
    scores: [usize; 2],
}

impl Game {
    pub fn new(size: BoardSize, first: Side) -> Self {
        Self {
            size,
            geometry: Geometry::new(size),
            first,
            to_move: first,
            history: Vec::with_capacity(size.edges()),
            drawn: 0,
            owners: vec![None; size.boxes()],
            scores: [0, 0],
        }
    }

    /// 引いた辺の集合．
    pub const fn drawn(&self) -> u64 {
        self.drawn
    }

    pub fn is_drawn(&self, edge: usize) -> bool {
        edge < self.size.edges() && self.drawn & (1_u64 << edge) != 0
    }

    /// 箱 `index` を取った側．
    pub fn owner(&self, index: usize) -> Option<Side> {
        self.owners.get(index).copied().flatten()
    }

    pub fn score(&self, side: Side) -> usize {
        self.scores[side.index()]
    }

    /// `side` から見たこれまでの得点差．
    pub fn score_diff(&self, side: Side) -> i32 {
        self.score(side) as i32 - self.score(side.other()) as i32
    }

    /// まだ誰のものでもない箱の数．
    pub fn remaining_boxes(&self) -> usize {
        self.size.boxes() - self.scores[0] - self.scores[1]
    }

    pub fn legal_moves(&self) -> Vec<usize> {
        if self.is_over() {
            return Vec::new();
        }
        (0..self.size.edges()).filter(|&edge| !self.is_drawn(edge)).collect()
    }

    /// 辺を引く．閉じた箱の数を返す．閉じたら同じ側がもう 1 手引き，閉じなければ手番が移る．
    pub fn play(&mut self, edge: usize) -> Result<u8, MoveError> {
        if edge >= self.size.edges() {
            return Err(MoveError::OutOfRange);
        }
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        if self.is_drawn(edge) {
            return Err(MoveError::AlreadyDrawn);
        }
        let side = self.to_move;
        self.drawn |= 1_u64 << edge;
        let mut closed = 0;
        for index in self.geometry.boxes_of(edge).collect::<Vec<_>>() {
            let mask = self.geometry.box_masks[index];
            if self.drawn & mask == mask {
                self.owners[index] = Some(side);
                closed += 1;
            }
        }
        self.scores[side.index()] += usize::from(closed);
        self.history.push(Move { side, edge, closed });
        if closed == 0 {
            self.to_move = side.other();
        }
        Ok(closed)
    }

    pub fn is_over(&self) -> bool {
        self.drawn == self.size.full_mask()
    }

    pub fn outcome(&self) -> Option<Outcome> {
        if !self.is_over() {
            return None;
        }
        Some(match self.scores[0].cmp(&self.scores[1]) {
            std::cmp::Ordering::Greater => Outcome::Win(Side::Human),
            std::cmp::Ordering::Less => Outcome::Win(Side::Cpu),
            std::cmp::Ordering::Equal => Outcome::Draw,
        })
    }

    /// 辺 `edge` を引いたら閉じる箱の数．
    pub fn closes(&self, edge: usize) -> u8 {
        self.geometry.closes(self.drawn, edge)
    }

    /// 箱 `index` の価数．
    pub fn valence(&self, index: usize) -> u32 {
        self.geometry.valence(self.drawn, index)
    }

    /// 手番の側が先手か．
    pub fn mover_is_first(&self) -> bool {
        self.to_move == self.first
    }

    /// 直前の手の辺．
    pub fn last_edge(&self) -> Option<usize> {
        self.history.last().map(|step| step.edge)
    }

    /// 直前の手番（同じ側が続けて引いた手をまとめたもの）の辺．
    pub fn last_turn_edges(&self) -> Vec<usize> {
        let Some(last) = self.history.last() else {
            return Vec::new();
        };
        let mut edges = vec![last.edge];
        for step in self.history.iter().rev().skip(1) {
            // 同じ側が続けて引いたのは，前の手が箱を閉じたときだけ．
            if step.side != last.side || step.closed == 0 {
                break;
            }
            edges.push(step.edge);
        }
        edges.reverse();
        edges
    }
}

/// 点の列の文字（`a` から）．
pub fn dot_column_name(col: usize) -> char {
    char::from(b'a' + col as u8)
}

/// 点の名前 `a1`（列の文字＋上から 1 始まりの行の数字）．
pub fn dot_name(col: usize, row: usize) -> String {
    format!("{}{}", dot_column_name(col), row + 1)
}

/// 辺の表記 `a1-b1`（横）・`a1-a2`（縦）．常に左・上の点が先．
pub fn edge_name(size: BoardSize, edge: usize) -> String {
    match size.edge(edge) {
        Edge::Horizontal { row, col } => format!("{}-{}", dot_name(col, row), dot_name(col + 1, row)),
        Edge::Vertical { row, col } => format!("{}-{}", dot_name(col, row), dot_name(col, row + 1)),
    }
}

fn parse_dot(text: &str, size: BoardSize) -> Option<(usize, usize)> {
    let mut chars = text.chars();
    let letter = chars.next()?.to_ascii_lowercase();
    if !letter.is_ascii_lowercase() {
        return None;
    }
    let col = usize::from(letter as u8 - b'a');
    let digits = chars.as_str();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let row = digits.parse::<usize>().ok()?.checked_sub(1)?;
    (col <= size.cols && row <= size.rows).then_some((col, row))
}

/// 辺の表記を辺の番号に直す．逆順（`b1-a1`）も受ける．隣り合わない点・盤の外は `None`．
pub fn parse_edge(text: &str, size: BoardSize) -> Option<usize> {
    let (left, right) = text.trim().split_once('-')?;
    let (c1, r1) = parse_dot(left.trim(), size)?;
    let (c2, r2) = parse_dot(right.trim(), size)?;
    let ((ca, ra), (cb, rb)) = if (r1, c1) <= (r2, c2) {
        ((c1, r1), (c2, r2))
    } else {
        ((c2, r2), (c1, r1))
    };
    if ra == rb && cb == ca + 1 && ca < size.cols {
        Some(size.horizontal(ra, ca))
    } else if ca == cb && rb == ra + 1 && ra < size.rows {
        Some(size.vertical(ra, ca))
    } else {
        None
    }
}
