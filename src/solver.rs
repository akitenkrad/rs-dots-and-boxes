//! 辺が 24 本以下の盤の全解析（後退解析）．UI に依存しない．
//!
//! 値 `V(S)` は «引いた辺の集合 `S` から先，双方が最善を尽くしたときの，手番の側の残りの獲得数 − 相手の残りの獲得数»
//! （設計書 §3.1）．これまでの得点は含めない．点と箱は不偏ゲームなので `V(S)` は `S` だけで決まる．
//!
//! ```text
//! V(全辺) = 0
//! V(S) = max_{e ∉ S} { c(S,e) + V(S∪{e})   (c > 0: 閉じたので同じ側がもう 1 手．符号を反転しない)
//!                     { −V(S∪{e})          (c = 0: 手番が移る) }
//! ```
//!
//! `S ∪ {e}` は `S` より数として大きいので，`S` を `2^p − 1` から 0 へ降順に回すだけで後続の値が先に求まる．
//! 表は `i8` の密な配列で，辺の集合をそのまま添字にする．対称性は使わない．

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::game::{BoardSize, Geometry};

/// 全解析の表．
#[derive(Debug)]
pub struct Table {
    pub size: BoardSize,
    geometry: Geometry,
    values: Box<[i8]>,
}

impl Table {
    /// 表を作る．全解析の対象でない盤なら `None`．
    pub fn build(size: BoardSize) -> Option<Self> {
        if !size.solvable() {
            return None;
        }
        let geometry = Geometry::new(size);
        let values = solve_values(&geometry);
        Some(Self { size, geometry, values })
    }

    /// `V(S)`（手番の側から見た残りの箱の得点差）．
    pub fn value(&self, drawn: u64) -> i32 {
        i32::from(self.values[drawn as usize])
    }

    /// 手番の側が辺 `edge` を引いたときの，手番の側から見た残りの箱の得点差（引いた辺で閉じた箱を含む）．
    pub fn move_value(&self, drawn: u64, edge: usize) -> i32 {
        let next = drawn | (1_u64 << edge);
        let closed = i32::from(self.geometry.closes(drawn, edge));
        if closed > 0 { closed + self.value(next) } else { -self.value(next) }
    }

    /// 最善の辺（同点は全部）．
    pub fn best_moves(&self, drawn: u64) -> Vec<usize> {
        let full = self.size.full_mask();
        let best = self.value(drawn);
        (0..self.size.edges())
            .filter(|&edge| (full & !drawn) & (1_u64 << edge) != 0)
            .filter(|&edge| self.move_value(drawn, edge) == best)
            .collect()
    }

    /// 表の大きさ（バイト）．
    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// 表を作る（後退解析の本体）．
fn solve_values(geometry: &Geometry) -> Box<[i8]> {
    let size = geometry.size;
    let edges = size.edges();
    let full = size.full_mask();
    // 辺ごとに隣の箱のマスク（無ければ 0）．
    let neighbours = (0..edges)
        .map(|edge| {
            let mut masks = [0_u64; 2];
            for (slot, index) in masks.iter_mut().zip(geometry.boxes_of(edge)) {
                *slot = geometry.box_masks[index];
            }
            masks
        })
        .collect::<Vec<_>>();
    let mut values = vec![0_i8; 1_usize << edges].into_boxed_slice();
    for drawn in (0..full).rev() {
        let mut free = full & !drawn;
        let mut best = i8::MIN;
        while free != 0 {
            let edge = free.trailing_zeros() as usize;
            let bit = 1_u64 << edge;
            free &= free - 1;
            let next = drawn | bit;
            let [first, second] = neighbours[edge];
            let closed = i8::from(first != 0 && next & first == first) + i8::from(second != 0 && next & second == second);
            let after = values[next as usize];
            let value = if closed > 0 { closed + after } else { -after };
            if value > best {
                best = value;
            }
        }
        values[drawn as usize] = best;
    }
    values
}

static CACHE: OnceLock<Mutex<HashMap<BoardSize, Arc<Table>>>> = OnceLock::new();

/// 盤の大きさごとに 1 回だけ作り，以後は使い回す（セッション中は再計算しない）．全解析の対象でない盤なら `None`．
pub fn table(size: BoardSize) -> Option<Arc<Table>> {
    if !size.solvable() {
        return None;
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(table) = cache.lock().ok()?.get(&size) {
        return Some(Arc::clone(table));
    }
    // 計算中は鍵をかけない（別の大きさの盤を同時に求められるように）．
    let built = Arc::new(Table::build(size)?);
    let mut guard = cache.lock().ok()?;
    Some(Arc::clone(guard.entry(size).or_insert(built)))
}

/// 表がすでに作られているか．
pub fn is_cached(size: BoardSize) -> bool {
    CACHE
        .get()
        .and_then(|cache| cache.lock().ok().map(|guard| guard.contains_key(&size)))
        .unwrap_or(false)
}
