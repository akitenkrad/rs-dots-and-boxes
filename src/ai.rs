//! CPU プレイヤーと，依存を増やさない xorshift 乱数．
//!
//! | 難しさ | 全解析の盤（辺 ≤ 24） | それより大きい盤 |
//! |---|---|---|
//! | Easy | 貪欲な初心者（閉じられる箱は取る → 渡さない辺 → 渡す箱が最も少ない辺） | 同じ |
//! | Normal | 表の最善手を 70%，残りは渡さない辺から乱択 | αβ（深さ 6・300 ms） |
//! | Strong | 表の最善手（同点は乱択） | αβ（深さ上限なし・1,000 ms の反復深化） |

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::game::{Game, Geometry};
use crate::i18n::{Lang, Msg};
use crate::search::{SearchLimits, best_moves, search};
use crate::solver::Table;

/// Normal が表の最善手を選ぶ割合（%）．
pub const NORMAL_BEST_PERCENT: u32 = 70;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Strong,
}

impl Difficulty {
    pub const fn next(self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Strong,
            Self::Strong => Self::Easy,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Easy => Msg::Easy.text(lang),
            Self::Normal => Msg::Normal.text(lang),
            Self::Strong => Msg::Strong.text(lang),
        }
    }

    /// 全解析の表を使うか（表ができるまで CPU は待つ）．
    pub const fn uses_table(self) -> bool {
        !matches!(self, Self::Easy)
    }

    /// 全解析の上限を超える盤での探索の設定．Easy は探索しない．
    pub const fn search_limits(self) -> Option<SearchLimits> {
        match self {
            Self::Easy => None,
            Self::Normal => Some(SearchLimits {
                max_depth: Some(6),
                time_limit: Some(Duration::from_millis(300)),
            }),
            Self::Strong => Some(SearchLimits {
                max_depth: None,
                time_limit: Some(Duration::from_millis(1_000)),
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn seeded() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Self::from_seed(seed)
    }

    pub const fn from_seed(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }

    pub fn range(&mut self, low: usize, high: usize) -> usize {
        debug_assert!(low <= high);
        low + self.next_u64() as usize % (high - low + 1)
    }

    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u64 << 24) as f32
    }

    pub fn chance(&mut self, percent: u32) -> bool {
        self.range(0, 99) < percent as usize
    }
}

/// 箱を閉じる辺．
pub fn capturing_edges(game: &Game) -> Vec<usize> {
    game.legal_moves().into_iter().filter(|&edge| game.closes(edge) > 0).collect()
}

/// 相手に箱を渡さない辺（閉じず，3 辺目も作らない辺）．
pub fn safe_edges(game: &Game) -> Vec<usize> {
    game.legal_moves()
        .into_iter()
        .filter(|&edge| game.closes(edge) == 0 && game.geometry.boxes_of(edge).all(|index| game.valence(index) != 2))
        .collect()
}

/// 手番の側が閉じない辺 `edge` を引いたあと，相手が貪欲に取れる箱の数．
pub fn handout_size(geometry: &Geometry, drawn: u64, edge: usize) -> usize {
    let full = geometry.size.full_mask();
    let mut drawn = drawn | (1 << edge);
    let mut taken = 0;
    loop {
        let free = full & !drawn;
        let Some(capture) = (0..geometry.size.edges()).find(|&candidate| free & (1 << candidate) != 0 && geometry.closes(drawn, candidate) > 0)
        else {
            return taken;
        };
        taken += usize::from(geometry.closes(drawn, capture));
        drawn |= 1 << capture;
    }
}

/// 難しさに応じて辺を 1 本選ぶ．終局なら `None`．全解析の盤で Normal・Strong を使うときは `table` を渡す
/// （渡さなければ探索で代える）．
pub fn choose(game: &Game, difficulty: Difficulty, table: Option<&Table>, rng: &mut Rng) -> Option<usize> {
    let legal = game.legal_moves();
    if legal.is_empty() {
        return None;
    }
    match difficulty {
        Difficulty::Easy => Some(choose_easy(game, rng)),
        Difficulty::Normal | Difficulty::Strong => {
            let best = match table.filter(|table| table.size == game.size) {
                Some(table) => table.best_moves(game.drawn()),
                None => {
                    let limits = difficulty.search_limits().expect("Normal and Strong search");
                    let result = search(game, limits);
                    best_moves(&result)
                }
            };
            let best = if best.is_empty() { legal } else { best };
            if difficulty == Difficulty::Normal && table.is_some() && !rng.chance(NORMAL_BEST_PERCENT) {
                let safe = safe_edges(game);
                if !safe.is_empty() {
                    return Some(random_item(&safe, rng));
                }
            }
            Some(random_item(&best, rng))
        }
    }
}

/// 貪欲な初心者: 閉じられる箱はすべて取る．次に渡さない辺から乱択．無ければ渡す箱が最も少ない辺．
fn choose_easy(game: &Game, rng: &mut Rng) -> usize {
    let captures = capturing_edges(game);
    if !captures.is_empty() {
        return random_item(&captures, rng);
    }
    let safe = safe_edges(game);
    if !safe.is_empty() {
        return random_item(&safe, rng);
    }
    let legal = game.legal_moves();
    let sizes = legal
        .iter()
        .map(|&edge| handout_size(&game.geometry, game.drawn(), edge))
        .collect::<Vec<_>>();
    let smallest = sizes.iter().copied().min().unwrap_or(0);
    let candidates = legal
        .iter()
        .zip(&sizes)
        .filter_map(|(&edge, &size)| (size == smallest).then_some(edge))
        .collect::<Vec<_>>();
    random_item(&candidates, rng)
}

fn random_item(items: &[usize], rng: &mut Rng) -> usize {
    items[rng.range(0, items.len() - 1)]
}
