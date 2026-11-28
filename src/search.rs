//! 全解析の上限を超える盤の探索（推定）．negamax＋αβ枝刈り＋置換表＋反復深化．UI に依存しない．
//!
//! 値は全解析と同じ «残りの箱の得点差»（手番の側から見て．設計書 §3.1）．箱を閉じた手は符号を反転せずに足す
//! （同じ側が続けて引く）．閉じない手は符号を反転する．
//!
//! - **置換表**: 鍵は辺の集合だけ（手番も得点も入れない）．下限・上限の 2 つの境界と深さを持ち，深い方を残す．
//! - **捕獲**: 閉じられる箱がある局面では候補を絞る．相手に何も渡さない «ただ取り» があればそれだけ．
//!   そうでなければ «取る» と «最後の 2 箱（ループなら 4 箱）を渡す double-dealing» だけを生成する．
//! - **深さ**: 閉じる手は深さを消費しない．深さは手番が移る手だけを数える．
//! - **葉**: 鎖とループだけの局面（安全な辺が無い）は [`chains::simple_loony_value`] で正確に解く．
//!   それ以外は長い鎖の規則のパリティによる目安（推測を含むヒューリスティック）．
//!
//! 時間で深さが変わる探索は結果が揺れるので，テストは [`SearchLimits::depth`]（深さ固定・時間制限なし）で書く．

use std::time::{Duration, Instant};

use crate::chains::{self, LONG_CHAIN, Parity};
use crate::game::{BoardSize, Edge, Game, Geometry};

const INF: i32 = 100;
const NO_MOVE: u8 = u8::MAX;
const EXACT_DEPTH: u8 = u8::MAX;
const MAX_TABLE_BITS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchLimits {
    /// 深さ（手番が移る手の数）の上限．`None` なら残りの辺の数まで．
    pub max_depth: Option<u8>,
    pub time_limit: Option<Duration>,
}

impl SearchLimits {
    pub const fn unlimited() -> Self {
        Self {
            max_depth: None,
            time_limit: None,
        }
    }

    /// 深さ固定・時間制限なし．
    pub const fn depth(depth: u8) -> Self {
        Self {
            max_depth: Some(depth),
            time_limit: None,
        }
    }
}

/// 辺ごとの探索の結果．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    /// 辺ごとに，手番の側がその辺を引いたときの，手番の側から見た残りの箱の得点差（引いた辺で閉じた箱を含む）．
    /// 引き済みの辺と，時間内に値が出なかった辺は `None`．
    pub values: Vec<Option<i32>>,
    /// 辺ごとに，値が読み切った（目安を使っていない）ものか．
    pub exact: Vec<bool>,
    /// 最後に完了した反復の深さ．
    pub completed_depth: u8,
    /// 全ての辺の値を読み切ったか．
    pub exhaustive: bool,
}

impl SearchResult {
    /// 最善の値．
    pub fn best_value(&self) -> Option<i32> {
        self.values.iter().flatten().copied().max()
    }
}

/// 最善の辺（同点は全部）．
pub fn best_moves(result: &SearchResult) -> Vec<usize> {
    let Some(best) = result.best_value() else {
        return Vec::new();
    };
    result
        .values
        .iter()
        .enumerate()
        .filter_map(|(edge, value)| (*value == Some(best)).then_some(edge))
        .collect()
}

#[derive(Clone, Copy, Default)]
struct Entry {
    key: u64,
    lower: i8,
    upper: i8,
    depth: u8,
    best: u8,
    valid: bool,
    exact: bool,
}

struct Context<'a> {
    geometry: &'a Geometry,
    full: u64,
    table: Vec<Entry>,
    shift: u32,
    deadline: Option<Instant>,
    nodes: u64,
    aborted: bool,
    /// 目安（ヒューリスティック）を使った回数．値が読み切りかどうかの判定に使う．
    inexact: u64,
    /// 辺ごとの «盤の中央からの近さ» の順位（小さいほど中央）．
    centrality: Vec<u32>,
}

impl Context<'_> {
    fn expired(&mut self) -> bool {
        self.nodes = self.nodes.wrapping_add(1);
        if self.nodes & 0xff != 0 {
            return false;
        }
        let expired = self.deadline.is_some_and(|deadline| Instant::now() >= deadline);
        self.aborted |= expired;
        expired
    }

    fn slot(&self, drawn: u64) -> usize {
        (drawn.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> self.shift) as usize
    }
}

/// 対局の現在の局面を探索する．
pub fn search(game: &Game, limits: SearchLimits) -> SearchResult {
    search_position(&game.geometry, game.drawn(), game.mover_is_first(), limits)
}

/// 辺の集合 `drawn` の局面を探索する．`mover_is_first` は手番の側が先手か（葉の目安だけが使う）．
pub fn search_position(geometry: &Geometry, drawn: u64, mover_is_first: bool, limits: SearchLimits) -> SearchResult {
    let size = geometry.size;
    let edges = size.edges();
    let full = size.full_mask();
    let mut result = SearchResult {
        values: vec![None; edges],
        exact: vec![false; edges],
        completed_depth: 0,
        exhaustive: drawn == full,
    };
    if drawn == full {
        return result;
    }
    let bits = edges.min(MAX_TABLE_BITS);
    let mut context = Context {
        geometry,
        full,
        table: vec![Entry::default(); 1 << bits],
        shift: 64 - bits as u32,
        deadline: limits.time_limit.map(|limit| Instant::now() + limit),
        nodes: 0,
        aborted: false,
        inexact: 0,
        centrality: centrality(size),
    };
    let remaining = (full & !drawn).count_ones() as u8;
    let target = limits.max_depth.unwrap_or(remaining).min(remaining).max(1);
    let mut root_moves = (0..edges).filter(|&edge| (full & !drawn) & (1 << edge) != 0).collect::<Vec<_>>();
    root_moves.sort_by_key(|&edge| {
        (
            geometry.closes(drawn, edge) == 0,
            creates_capturable(geometry, drawn, edge),
            context.centrality[edge],
        )
    });

    for depth in 1..=target {
        if context.deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            break;
        }
        context.aborted = false;
        let mut values = vec![None; edges];
        let mut exact = vec![false; edges];
        for &edge in &root_moves {
            let before = context.inexact;
            let closed = i32::from(geometry.closes(drawn, edge));
            let child = drawn | (1 << edge);
            let value = if closed > 0 {
                closed + negamax(&mut context, child, depth, -INF, INF, mover_is_first)
            } else {
                -negamax(&mut context, child, depth - 1, -INF, INF, !mover_is_first)
            };
            if context.aborted {
                break;
            }
            values[edge] = Some(value);
            exact[edge] = context.inexact == before;
        }
        if context.aborted {
            break;
        }
        let all_exact = root_moves.iter().all(|&edge| exact[edge]);
        result.values = values;
        result.exact = exact;
        result.completed_depth = depth;
        result.exhaustive = all_exact;
        if all_exact {
            break;
        }
    }
    result
}

fn centrality(size: BoardSize) -> Vec<u32> {
    (0..size.edges())
        .map(|edge| {
            let (x, y) = match size.edge(edge) {
                Edge::Horizontal { row, col } => (2 * col + 1, 2 * row),
                Edge::Vertical { row, col } => (2 * col, 2 * row + 1),
            };
            (x.abs_diff(size.cols) + y.abs_diff(size.rows)) as u32
        })
        .collect()
}

/// 辺を引くと価数 1 の箱（相手が取れる箱）ができるか．
fn creates_capturable(geometry: &Geometry, drawn: u64, edge: usize) -> bool {
    geometry
        .boxes_of(edge)
        .any(|index| geometry.valence(drawn, index) == 2 && geometry.closes(drawn, edge) == 0)
}

/// 箱 `index`（価数 1 か 2）の引かれていない辺のうち `except` 以外のもの．
fn other_free_edge(geometry: &Geometry, full: u64, drawn: u64, index: usize, except: usize) -> Option<usize> {
    let free = geometry.box_masks[index] & full & !drawn & !(1 << except);
    (free != 0).then(|| free.trailing_zeros() as usize)
}

/// 閉じられる箱がある局面で探索が生成する候補（テスト用）．閉じられる箱が無ければ `None`．
#[doc(hidden)]
pub fn capture_candidates(geometry: &Geometry, drawn: u64) -> Option<Vec<usize>> {
    let valences = (0..geometry.size.boxes()).map(|index| geometry.valence(drawn, index)).collect::<Vec<_>>();
    capture_moves(geometry, geometry.size.full_mask(), drawn, &valences)
}

/// 閉じられる箱から続く «取れる列» を辿った結果．
struct CaptureRun {
    /// 最初に引く辺（箱を閉じる）．
    first: usize,
    /// 列の箱の数．
    length: usize,
    /// 反対の端も取れる箱（価数 1）か．
    both_ends: bool,
    /// 列の中の辺（`edges[0] == first`）．
    edges: Vec<usize>,
}

/// 価数 1 の箱 `start` から，価数 2 の箱を辿って列の終わりまで進む．
fn capture_run(geometry: &Geometry, full: u64, drawn: u64, valences: &[u32], start: usize) -> CaptureRun {
    let first = (geometry.box_masks[start] & full & !drawn).trailing_zeros() as usize;
    let mut edges = vec![first];
    let mut length = 1;
    let mut previous = start;
    let mut edge = first;
    loop {
        let Some(current) = geometry.boxes_of(edge).find(|&index| index != previous) else {
            return CaptureRun {
                first,
                length,
                both_ends: false,
                edges,
            };
        };
        match valences[current] {
            1 => {
                return CaptureRun {
                    first,
                    length: length + 1,
                    both_ends: true,
                    edges,
                };
            }
            2 => {
                length += 1;
                let Some(next) = other_free_edge(geometry, full, drawn, current, edge) else {
                    return CaptureRun {
                        first,
                        length,
                        both_ends: false,
                        edges,
                    };
                };
                edges.push(next);
                previous = current;
                edge = next;
            }
            _ => {
                return CaptureRun {
                    first,
                    length,
                    both_ends: false,
                    edges,
                };
            }
        }
    }
}

/// 閉じられる箱がある局面の候補．`None` なら閉じられる箱は無い．
///
/// 閉じられる箱から続く列ごとに見る．
/// - 渡す手（double-dealing）の余地が無い列（片側だけ取れる 1 箱，両側から取れる 2〜3 箱）と，
///   取った後もまだ渡す手を選べる列（片側だけ取れる 3 箱以上，両側から取れる 5 箱以上）は，取るのが最善なのでその 1 手だけ．
/// - そうでない列（片側だけ取れる 2 箱，両側から取れる 4 箱）は «取る» と «渡す» の 2 手．
fn capture_moves(geometry: &Geometry, full: u64, drawn: u64, valences: &[u32]) -> Option<Vec<usize>> {
    let mut moves = Vec::new();
    for (index, &valence) in valences.iter().enumerate() {
        if valence != 1 {
            continue;
        }
        let run = capture_run(geometry, full, drawn, valences, index);
        let decline = match (run.both_ends, run.length) {
            // 片側だけ取れる 2 箱: 2 箱目の向こう側を引いて 2 箱を渡す．
            (false, 2) => run.edges.get(1).copied(),
            // 両側から取れる 4 箱: 真ん中を引いて 2 箱ずつ渡す．
            (true, 4) => run.edges.get(1).copied(),
            _ => return Some(vec![run.first]),
        };
        if !moves.contains(&run.first) {
            moves.push(run.first);
        }
        if let Some(decline) = decline
            && geometry.closes(drawn, decline) == 0
            && !moves.contains(&decline)
        {
            moves.push(decline);
        }
    }
    (!moves.is_empty()).then_some(moves)
}

fn negamax(context: &mut Context, drawn: u64, depth: u8, mut alpha: i32, mut beta: i32, mover_is_first: bool) -> i32 {
    if drawn == context.full {
        return 0;
    }
    if context.expired() {
        return 0;
    }
    let geometry = context.geometry;
    let full = context.full;

    let slot = context.slot(drawn);
    let entry = context.table[slot];
    let mut tt_best = NO_MOVE;
    if entry.valid && entry.key == drawn {
        tt_best = entry.best;
        if entry.exact || entry.depth >= depth {
            let (lower, upper) = (i32::from(entry.lower), i32::from(entry.upper));
            if !entry.exact {
                context.inexact += 1;
            }
            if lower >= beta || lower == upper {
                return lower;
            }
            if upper <= alpha {
                return upper;
            }
            alpha = alpha.max(lower);
            beta = beta.min(upper);
        }
    }

    let valences = (0..geometry.size.boxes()).map(|index| geometry.valence(drawn, index)).collect::<Vec<_>>();
    let remaining = valences.iter().filter(|&&valence| valence > 0).count() as i32;
    let captures = capture_moves(geometry, full, drawn, &valences);
    if captures.is_none() {
        if valences.iter().all(|&valence| valence == 0 || valence == 2) {
            let summary = chains::analyze(geometry, drawn);
            return chains::simple_loony_value(&summary.chains, &summary.loops);
        }
        if depth == 0 {
            context.inexact += 1;
            return heuristic(geometry, drawn, mover_is_first, remaining);
        }
    }

    let moves = match captures {
        Some(moves) => moves,
        None => ordered_moves(context, drawn, &valences, tt_best),
    };
    let original_alpha = alpha;
    let original_beta = beta;
    let before = context.inexact;
    let mut best = -INF;
    let mut best_move = NO_MOVE;
    for edge in moves {
        let closed = i32::from(geometry.closes(drawn, edge));
        let child = drawn | (1 << edge);
        let value = if closed > 0 {
            closed + negamax(context, child, depth, alpha - closed, beta - closed, mover_is_first)
        } else {
            -negamax(context, child, depth.saturating_sub(1), -beta, -alpha, !mover_is_first)
        };
        if context.aborted {
            return 0;
        }
        if value > best {
            best = value;
            best_move = edge as u8;
        }
        alpha = alpha.max(value);
        if alpha >= beta {
            break;
        }
    }

    let exact = context.inexact == before;
    let (lower, upper) = if best <= original_alpha {
        (-INF, best)
    } else if best >= original_beta {
        (best, INF)
    } else {
        (best, best)
    };
    let stored_depth = if exact { EXACT_DEPTH } else { depth };
    let old = context.table[slot];
    let replace = !old.valid || old.key != drawn || stored_depth >= old.depth;
    if replace {
        let (lower, upper) = if old.valid && old.key == drawn && old.depth == stored_depth && old.exact == exact {
            (lower.max(i32::from(old.lower)), upper.min(i32::from(old.upper)))
        } else {
            (lower, upper)
        };
        context.table[slot] = Entry {
            key: drawn,
            lower: lower as i8,
            upper: upper as i8,
            depth: stored_depth,
            best: best_move,
            valid: true,
            exact,
        };
    }
    best
}

/// 閉じられる箱が無い局面の手の順序: 置換表の最善手 → 安全な辺（盤の中央から外へ）→ 箱を渡す辺（渡す数の少ない順）．
fn ordered_moves(context: &Context, drawn: u64, valences: &[u32], tt_best: u8) -> Vec<usize> {
    let geometry = context.geometry;
    let free = context.full & !drawn;
    let component = component_lengths(geometry, drawn, valences);
    let mut moves = (0..geometry.size.edges())
        .filter(|&edge| free & (1 << edge) != 0)
        .map(|edge| {
            let given = geometry
                .boxes_of(edge)
                .filter(|&index| valences[index] == 2)
                .map(|index| component[index])
                .max()
                .unwrap_or(0);
            let key = (u8::from(edge as u8 != tt_best), given, context.centrality[edge], edge);
            (key, edge)
        })
        .collect::<Vec<_>>();
    moves.sort_unstable();
    moves.into_iter().map(|(_, edge)| edge).collect()
}

/// 価数 2 の箱ごとに，その箱を含む成分の長さ（それ以外の箱は 0）．
fn component_lengths(geometry: &Geometry, drawn: u64, valences: &[u32]) -> Vec<u32> {
    let boxes = valences.len();
    let full = geometry.size.full_mask();
    let mut lengths = vec![0; boxes];
    let mut seen = vec![false; boxes];
    for start in 0..boxes {
        if seen[start] || valences[start] != 2 {
            continue;
        }
        let mut members = vec![start];
        seen[start] = true;
        let mut cursor = 0;
        while cursor < members.len() {
            let index = members[cursor];
            cursor += 1;
            let mut free = geometry.box_masks[index] & full & !drawn;
            while free != 0 {
                let edge = free.trailing_zeros() as usize;
                free &= free - 1;
                if let Some(other) = geometry.boxes_of(edge).find(|&other| other != index)
                    && valences[other] == 2
                    && !seen[other]
                {
                    seen[other] = true;
                    members.push(other);
                }
            }
        }
        let length = members.len() as u32;
        for index in members {
            lengths[index] = length;
        }
    }
    lengths
}

/// 葉の目安（推測を含むヒューリスティック．設計書 §3.3）．長い鎖の規則のパリティが手番の側に合っていれば `+P`，
/// 合っていなければ `−P`．`P` は «長い鎖とループに含まれる箱の数 − 4 × (成分の数 − 1)» を 0 以上に丸めた値．
fn heuristic(geometry: &Geometry, drawn: u64, mover_is_first: bool, remaining: i32) -> i32 {
    let summary = chains::analyze(geometry, drawn);
    let long = summary.chains.iter().filter(|&&length| length >= LONG_CHAIN).copied().collect::<Vec<_>>();
    let components = long.len() + summary.loops.len();
    let boxes = long.iter().sum::<usize>() + summary.loops.iter().sum::<usize>();
    let control = (boxes as i32 - 4 * (components as i32 - 1)).max(0);
    let parity = Parity::new(geometry.size, long.len());
    // 先手は (点 + 長い鎖) を偶数に，後手は奇数にしたい．
    let mover_wants_even = mover_is_first;
    let value = if parity.is_even() == mover_wants_even { control } else { -control };
    value.clamp(-remaining, remaining)
}
