//! 結果画面の «評価の推移の帯» と悪手の判定（設計書 §4）．UI に依存しない．
//!
//! 帯の 1 区画は 1 手（辺 1 本）で，その手を引いた後の局面の値を表示する側（`perspective`）の視点に直して並べる．
//! 値は **最終の得点差**（これまでの得点差 ＋ 残りの値）．表と探索が返す «残りの値» は手番の側から見たものなので，
//! 手番の側の値を表示する側へ直す（手番の側が表示する側ならそのまま，相手なら符号を反転）．
//! 閉じる手の後は同じ側が続けて引くので，手番が変わらず符号も変わらない（設計書 §3.1）．
//!
//! - **全解析の盤**（辺 24 本以下）は全解析の表を引く **理論値**．3 段階は勝ち（差 > 0）・引き分け（差 = 0）・負け（差 < 0）．
//! - **それより大きい盤** は深さ [`ESTIMATE_DEPTH`]（閉じる手は数えない）・時間制限なしの探索の **推定**．
//!   3 段階は優勢（差 ≥ [`AHEAD_MARGIN`]）・互角・劣勢（差 ≤ −[`AHEAD_MARGIN`]）．探索が読み切った値は理論値と同じに扱う．
//! - 終局した局面は表も探索も使わず，実際の得点差．
//!
//! 悪手（設計書 §4.2．§12 Q2 (A)）は，指した側から見た «指す前の局面の最善値» と «指した後の値» を比べて
//! - 理論値: 勝敗の区分が悪くなった（勝ち → 引き分け・負け，引き分け → 負け）か，値が [`BLUNDER_DROP`] 以上下がった手．
//! - 推定: 優勢 → 劣勢へ転落したか，推定値が [`ESTIMATE_BLUNDER_DROP`] 以上下がった手（前後とも読み切りなら理論値の規則）．
//!
//! 推定の深さと閾値を選んだ根拠（同梱の棋譜と乱数の自己対戦の評価の列）は `docs/development.md` にある．

use std::sync::Arc;

use crate::game::{BoardSize, Game, Side};
use crate::search::{SearchLimits, search};
use crate::solver::{self, Table};

/// 推定に使う探索の深さ（手番が移る手の数．閉じる手は数えない）．
pub const ESTIMATE_DEPTH: u8 = 4;
/// 推定で優勢・劣勢とみなす得点差の絶対値の下限．これより小さい差は互角．
pub const AHEAD_MARGIN: i32 = 4;
/// 理論値の悪手とみなす，指した側から見た値の下がり幅の下限（箱 2 個分）．
pub const BLUNDER_DROP: i32 = 4;
/// 推定の悪手とみなす，指した側から見た推定値の下がり幅の下限．
pub const ESTIMATE_BLUNDER_DROP: i32 = 4;

/// 帯の値の求め方．
#[derive(Clone, Debug)]
pub enum Evaluator {
    /// 全解析の表（理論値）．
    Exact(Arc<Table>),
    /// 深さ固定・時間制限なしの探索（推定）．
    Estimate { depth: u8 },
}

impl Evaluator {
    /// 盤に合った求め方: 全解析の盤は表（まだ無ければここで作る），それより大きい盤は深さ [`ESTIMATE_DEPTH`] の探索．
    pub fn for_size(size: BoardSize) -> Self {
        match solver::table(size) {
            Some(table) => Self::Exact(table),
            None => Self::Estimate { depth: ESTIMATE_DEPTH },
        }
    }

    /// 推定か（凡例に «推定» と出す）．
    pub fn is_estimate(&self) -> bool {
        matches!(self, Self::Estimate { .. })
    }

    /// 局面の値．
    pub fn position_value(&self, game: &Game) -> PositionValue {
        if game.is_over() {
            return PositionValue {
                to_move: game.to_move,
                value: game.score_diff(game.to_move),
                exact: true,
            };
        }
        let current = game.score_diff(game.to_move);
        match self {
            Self::Exact(table) => PositionValue {
                to_move: game.to_move,
                value: current + table.value(game.drawn()),
                exact: true,
            },
            Self::Estimate { depth } => {
                let result = search(game, SearchLimits::depth(*depth));
                PositionValue {
                    to_move: game.to_move,
                    value: current + result.best_value().unwrap_or(0),
                    exact: result.exhaustive,
                }
            }
        }
    }
}

/// 局面の値: 手番の側から見た最終の得点差（双方最善，または推定）．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PositionValue {
    /// この値を見ている側（局面の手番の側）．
    pub to_move: Side,
    /// `to_move` から見た最終の得点差．
    pub value: i32,
    /// 理論値（表・読み切った探索・終局）か．
    pub exact: bool,
}

impl PositionValue {
    /// `side` から見た値（得点差は零和なので，相手から見た値は符号を反転したもの）．
    pub fn from(&self, side: Side) -> i32 {
        if side == self.to_move { self.value } else { -self.value }
    }
}

/// 表示する側から見た局面の段階（理論値なら勝ち・引き分け・負け，推定なら優勢・互角・劣勢）．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Standing {
    Behind,
    Even,
    Ahead,
}

/// 値の段階．`exact` なら符号で（勝ち・引き分け・負け），そうでなければ [`AHEAD_MARGIN`] で分ける．
pub fn standing(value: i32, exact: bool) -> Standing {
    let margin = if exact { 1 } else { AHEAD_MARGIN };
    if value >= margin {
        Standing::Ahead
    } else if value <= -margin {
        Standing::Behind
    } else {
        Standing::Even
    }
}

/// 悪手か．`before` は指す前の局面の最善値，`after` は指した後の値で，どちらも **指した側** から見た最終の得点差．
/// `exact` は前後の値がどちらも理論値か．
///
/// - 理論値: 勝敗の区分が悪くなった（勝ち → 引き分け・負け，引き分け → 負け）か，[`BLUNDER_DROP`] 以上下がった．
/// - 推定: 優勢 → 劣勢へ転落したか，[`ESTIMATE_BLUNDER_DROP`] 以上下がった．
pub fn is_blunder(before: i32, after: i32, exact: bool) -> bool {
    if exact {
        standing(after, true) < standing(before, true) || before - after >= BLUNDER_DROP
    } else {
        (standing(before, false) == Standing::Ahead && standing(after, false) == Standing::Behind) || before - after >= ESTIMATE_BLUNDER_DROP
    }
}

/// 帯の 1 区画（1 手）．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailPoint {
    /// この辺を引いた側．
    pub mover: Side,
    /// 引いた辺．
    pub edge: usize,
    /// この辺で閉じた箱の数．
    pub closed: u8,
    /// この辺を引いた後の局面の，`perspective` の側から見た最終の得点差．
    pub value: i32,
    /// `value` が理論値（表・読み切った探索・終局）か．
    pub exact: bool,
    /// `value` の段階．
    pub standing: Standing,
    /// 悪手か（[`is_blunder`]）．
    pub blunder: bool,
}

/// 盤の大きさ `size`・先手 `first` から始めて，`moves`（辺）の各手を引いた後の局面を，`perspective` の側から見た
/// 値で並べる．求め方は盤に合ったもの（[`Evaluator::for_size`]）．合法でない手に出会ったら，そこまでの点を返す．
pub fn evaluation_trail(size: BoardSize, first: Side, moves: &[usize], perspective: Side) -> Vec<TrailPoint> {
    evaluation_trail_with(&Evaluator::for_size(size), size, first, moves, perspective)
}

/// [`evaluation_trail`] の求め方を指定する形．
pub fn evaluation_trail_with(evaluator: &Evaluator, size: BoardSize, first: Side, moves: &[usize], perspective: Side) -> Vec<TrailPoint> {
    let mut game = Game::new(size, first);
    let mut points = Vec::with_capacity(moves.len());
    // 指す前の局面の値（手番の側＝指す側から見た値）．
    let mut before = evaluator.position_value(&game);
    for &edge in moves {
        let mover = game.to_move;
        let Ok(closed) = game.play(edge) else {
            break;
        };
        let after = evaluator.position_value(&game);
        // 指した後の局面の手番は，閉じたなら指した側のまま，閉じなければ相手（`PositionValue::from` が符号を直す）．
        let blunder = is_blunder(before.from(mover), after.from(mover), before.exact && after.exact);
        let value = after.from(perspective);
        points.push(TrailPoint {
            mover,
            edge,
            closed,
            value,
            exact: after.exact,
            standing: standing(value, after.exact),
            blunder,
        });
        before = after;
    }
    points
}

/// 側ごとの悪手の数．
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlunderCounts {
    pub human: usize,
    pub cpu: usize,
}

impl BlunderCounts {
    pub fn of(&self, side: Side) -> usize {
        match side {
            Side::Human => self.human,
            Side::Cpu => self.cpu,
        }
    }
}

/// 悪手の数（側ごと）．
pub fn blunder_counts(points: &[TrailPoint]) -> BlunderCounts {
    points
        .iter()
        .filter(|point| point.blunder)
        .fold(BlunderCounts::default(), |mut counts, point| {
            match point.mover {
                Side::Human => counts.human += 1,
                Side::Cpu => counts.cpu += 1,
            }
            counts
        })
}
