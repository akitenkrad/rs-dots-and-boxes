//! 鎖とループの列挙，長い鎖の規則のパリティ，鎖とループだけの終盤の値．UI に依存しない．
//!
//! 箱を «引かれていない辺の数（価数）» で見る．価数 1 の箱は今すぐ取れる箱．価数 2 の箱が引かれていない辺で
//! つながったものを成分とし，どの箱の両側も成分の中の箱につながっていればループ，そうでなければ鎖とする．

use std::cell::RefCell;
use std::collections::HashMap;

use crate::game::{BoardSize, Geometry};

/// 長い鎖の長さの下限（3 箱以上）．
pub const LONG_CHAIN: usize = 3;

/// 局面の鎖とループの一覧．
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chains {
    /// 今すぐ取れる箱（価数 1）の数．
    pub capturable: usize,
    /// 鎖の長さ（降順）．
    pub chains: Vec<usize>,
    /// ループの長さ（降順）．
    pub loops: Vec<usize>,
    /// 価数 3 以上の箱の数．
    pub open_boxes: usize,
}

impl Chains {
    /// 長い鎖（3 箱以上）の数．ループは数えない．
    pub fn long_chains(&self) -> usize {
        self.chains.iter().filter(|&&length| length >= LONG_CHAIN).count()
    }

    /// 短い鎖（1〜2 箱）の数．
    pub fn short_chains(&self) -> usize {
        self.chains.len() - self.long_chains()
    }

    /// 鎖とループだけの局面か（全ての箱の価数が 0 か 2）．このとき安全な辺は 1 本も無い．
    pub fn is_simple_loony(&self) -> bool {
        self.capturable == 0 && self.open_boxes == 0
    }
}

/// 鎖とループを列挙する．
pub fn analyze(geometry: &Geometry, drawn: u64) -> Chains {
    let boxes = geometry.size.boxes();
    let valences = (0..boxes).map(|index| geometry.valence(drawn, index)).collect::<Vec<_>>();
    let mut result = Chains {
        capturable: valences.iter().filter(|&&valence| valence == 1).count(),
        open_boxes: valences.iter().filter(|&&valence| valence >= 3).count(),
        ..Chains::default()
    };
    let full = geometry.size.full_mask();
    let mut seen = vec![false; boxes];
    for start in 0..boxes {
        if seen[start] || valences[start] != 2 {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let mut length = 0;
        let mut closed = true;
        while let Some(index) = stack.pop() {
            length += 1;
            let mut free = geometry.box_masks[index] & full & !drawn;
            while free != 0 {
                let edge = free.trailing_zeros() as usize;
                free &= free - 1;
                match geometry.boxes_of(edge).find(|&other| other != index) {
                    Some(other) if valences[other] == 2 => {
                        if !seen[other] {
                            seen[other] = true;
                            stack.push(other);
                        }
                    }
                    _ => closed = false,
                }
            }
        }
        if closed {
            result.loops.push(length);
        } else {
            result.chains.push(length);
        }
    }
    result.chains.sort_unstable_by(|a, b| b.cmp(a));
    result.loops.sort_unstable_by(|a, b| b.cmp(a));
    result
}

/// 長い鎖の規則で見たパリティ．«先手は (点の数 + 長い鎖の数) を偶数に，後手は奇数にしたい»（Berlekamp 2000）．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parity {
    pub dots: usize,
    pub long_chains: usize,
    pub total: usize,
}

impl Parity {
    pub fn new(size: BoardSize, long_chains: usize) -> Self {
        let dots = size.dots();
        Self {
            dots,
            long_chains,
            total: dots + long_chains,
        }
    }

    pub fn is_even(self) -> bool {
        self.total.is_multiple_of(2)
    }

    /// 今の数のままなら先手に有利か（目安．今ある長い鎖は最終的な数ではない）．
    pub fn favours_first(self) -> bool {
        self.is_even()
    }
}

/// 鎖の長さの列とループの長さの列（どちらも昇順）．
type LoonyKey = (Vec<u8>, Vec<u8>);

thread_local! {
    static LOONY_MEMO: RefCell<HashMap<LoonyKey, i32>> = RefCell::new(HashMap::new());
}

/// 鎖とループだけの終盤（安全な辺が無い局面）の値．手番の側（どれかの成分を開けなければならない側）から見た，
/// 残りの箱の得点差．
///
/// 開けられた側は «全部取る» か «最後の 2 箱（ループなら 4 箱）を渡して手番を返す（double-dealing）» を選ぶ．
/// 2 箱の鎖は真ん中を開ける（hard-hearted handout）と渡す手を封じられる．
pub fn simple_loony_value(chains: &[usize], loops: &[usize]) -> i32 {
    let mut chains = chains.iter().map(|&length| length as u8).collect::<Vec<_>>();
    let mut loops = loops.iter().map(|&length| length as u8).collect::<Vec<_>>();
    chains.sort_unstable();
    loops.sort_unstable();
    loony(chains, loops)
}

fn loony(chains: Vec<u8>, loops: Vec<u8>) -> i32 {
    if chains.is_empty() && loops.is_empty() {
        return 0;
    }
    let key = (chains, loops);
    if let Some(value) = LOONY_MEMO.with(|memo| memo.borrow().get(&key).copied()) {
        return value;
    }
    let (chains, loops) = &key;
    let mut best = i32::MIN;
    for index in 0..chains.len() {
        if index > 0 && chains[index] == chains[index - 1] {
            continue;
        }
        let length = i32::from(chains[index]);
        let mut rest = chains.clone();
        rest.remove(index);
        let rest_value = loony(rest, loops.clone());
        // 開けられた側（次の手番）から見た値．取った後はその側が続けて残りを開ける．
        let taker = if length <= 2 {
            length + rest_value
        } else {
            (length + rest_value).max(length - 4 - rest_value)
        };
        best = best.max(-taker);
    }
    for index in 0..loops.len() {
        if index > 0 && loops[index] == loops[index - 1] {
            continue;
        }
        let length = i32::from(loops[index]);
        let mut rest = loops.clone();
        rest.remove(index);
        let rest_value = loony(chains.clone(), rest);
        let taker = (length + rest_value).max(length - 8 - rest_value);
        best = best.max(-taker);
    }
    LOONY_MEMO.with(|memo| memo.borrow_mut().insert(key.clone(), best));
    best
}
