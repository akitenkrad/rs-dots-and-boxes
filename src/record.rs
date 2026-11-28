//! `.dnbrec` 棋譜の読み書きと局面の再構成．
//!
//! ```text
//! # rs-dots-and-boxes record v1
//! cols  = 3
//! rows  = 3
//! first = human
//! human = Alice
//! cpu   = Bob
//!
//! b2-c2
//! a1-b1   # コメント
//! ```
//!
//! 1 行 1 手（辺 1 本）．手番は書かない（閉じたかどうかから決まる）．

use std::collections::HashSet;
use std::error::Error;
use std::fmt;

use crate::game::{BoardSize, Game, MAX_COLS, MAX_ROWS, MIN_COLS, MIN_ROWS, MoveError, Side, edge_name, parse_edge};
use crate::i18n::Lang;

/// 棋譜の拡張子．
pub const EXTENSION: &str = "dnbrec";

/// 盤の大きさ，先手，表示名，辺の列を持つ棋譜．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub size: BoardSize,
    pub first: Side,
    /// `[人間側, CPU側]` の表示名．
    pub names: [Option<String>; 2],
    pub moves: Vec<usize>,
}

impl Record {
    /// `ply` 手を適用した局面を返す．棋譜の範囲外なら `None`．
    pub fn game_at(&self, ply: usize) -> Option<Game> {
        if ply > self.moves.len() {
            return None;
        }
        let mut game = Game::new(self.size, self.first);
        for &edge in self.moves.iter().take(ply) {
            game.play(edge).ok()?;
        }
        Some(game)
    }

    /// 対局者の表示名を返す．
    pub fn name(&self, side: Side, lang: Lang) -> &str {
        let index = usize::from(side == Side::Cpu);
        self.names[index].as_deref().unwrap_or_else(|| side.label(lang))
    }

    /// 文字列形式の棋譜へ変換する．
    pub fn to_text(&self) -> String {
        to_text(self)
    }
}

/// 棋譜の構文・合法性の誤り．すべて入力上の行番号を持つ．
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    UnknownKey { line: usize, key: String },
    DuplicateKey { line: usize, key: String },
    HeaderAfterMove { line: usize },
    InvalidFirst { line: usize, value: String },
    InvalidSize { line: usize, key: String, value: String },
    EmptyName { line: usize, key: String },
    InvalidMove { line: usize, value: String },
    EdgeAlreadyDrawn { line: usize, edge: String },
    MoveAfterGameOver { line: usize },
}

impl RecordError {
    pub fn line(&self) -> usize {
        match self {
            Self::UnknownKey { line, .. }
            | Self::DuplicateKey { line, .. }
            | Self::HeaderAfterMove { line }
            | Self::InvalidFirst { line, .. }
            | Self::InvalidSize { line, .. }
            | Self::EmptyName { line, .. }
            | Self::InvalidMove { line, .. }
            | Self::EdgeAlreadyDrawn { line, .. }
            | Self::MoveAfterGameOver { line } => *line,
        }
    }
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line())?;
        match self {
            Self::UnknownKey { key, .. } => write!(f, "unknown key '{key}'"),
            Self::DuplicateKey { key, .. } => write!(f, "duplicate key '{key}'"),
            Self::HeaderAfterMove { .. } => f.write_str("header after first move"),
            Self::InvalidFirst { value, .. } => write!(f, "invalid first side '{value}' (expected human or cpu)"),
            Self::InvalidSize { key, value, .. } => {
                let range = if key == "cols" {
                    format!("{MIN_COLS}..={MAX_COLS}")
                } else {
                    format!("{MIN_ROWS}..={MAX_ROWS}")
                };
                write!(f, "{key} must be an integer in {range} (got '{value}')")
            }
            Self::EmptyName { key, .. } => write!(f, "{key} name must not be empty"),
            Self::InvalidMove { value, .. } => write!(f, "invalid edge '{value}' (two neighbouring dots such as a1-b1)"),
            Self::EdgeAlreadyDrawn { edge, .. } => write!(f, "edge {edge} is already drawn"),
            Self::MoveAfterGameOver { .. } => f.write_str("move after game over"),
        }
    }
}

impl Error for RecordError {}

/// UTF-8 の `.dnbrec` テキストを解析する．
pub fn parse(text: &str) -> Result<Record, RecordError> {
    let mut cols = BoardSize::default().cols;
    let mut rows = BoardSize::default().rows;
    let mut first = Side::Human;
    let mut names = [None, None];
    let mut raw_moves = Vec::new();
    let mut seen_keys = HashSet::new();
    let mut saw_move = false;

    for (index, raw_line) in text.lines().enumerate() {
        let line = index + 1;
        let content = raw_line.split_once('#').map_or(raw_line, |(before, _)| before).trim();
        if content.is_empty() {
            continue;
        }

        if let Some((raw_key, raw_value)) = content.split_once('=') {
            if saw_move {
                return Err(RecordError::HeaderAfterMove { line });
            }
            let key = raw_key.trim();
            let value = raw_value.trim();
            if !matches!(key, "cols" | "rows" | "first" | "human" | "cpu") {
                return Err(RecordError::UnknownKey { line, key: key.to_string() });
            }
            if !seen_keys.insert(key.to_string()) {
                return Err(RecordError::DuplicateKey { line, key: key.to_string() });
            }
            match key {
                "cols" => cols = parse_size(value, line, key, MIN_COLS, MAX_COLS)?,
                "rows" => rows = parse_size(value, line, key, MIN_ROWS, MAX_ROWS)?,
                "first" => {
                    first = match value {
                        "human" => Side::Human,
                        "cpu" => Side::Cpu,
                        _ => {
                            return Err(RecordError::InvalidFirst {
                                line,
                                value: value.to_string(),
                            });
                        }
                    };
                }
                "human" | "cpu" => {
                    if value.is_empty() {
                        return Err(RecordError::EmptyName { line, key: key.to_string() });
                    }
                    names[usize::from(key == "cpu")] = Some(value.to_string());
                }
                _ => unreachable!(),
            }
            continue;
        }

        saw_move = true;
        raw_moves.push((line, content.to_string()));
    }

    let size = BoardSize::new(cols, rows).expect("individually validated dimensions");
    let mut game = Game::new(size, first);
    let mut moves = Vec::with_capacity(raw_moves.len());
    for (line, value) in raw_moves {
        if game.is_over() {
            return Err(RecordError::MoveAfterGameOver { line });
        }
        let edge = parse_edge(&value, size).ok_or_else(|| RecordError::InvalidMove { line, value: value.clone() })?;
        match game.play(edge) {
            Ok(_) => moves.push(edge),
            Err(MoveError::AlreadyDrawn) => {
                return Err(RecordError::EdgeAlreadyDrawn {
                    line,
                    edge: edge_name(size, edge),
                });
            }
            Err(MoveError::GameOver) => return Err(RecordError::MoveAfterGameOver { line }),
            Err(MoveError::OutOfRange) => unreachable!("parse_edge returned an out-of-range edge"),
        }
    }

    Ok(Record { size, first, names, moves })
}

fn parse_size(value: &str, line: usize, key: &str, minimum: usize, maximum: usize) -> Result<usize, RecordError> {
    value
        .parse::<usize>()
        .ok()
        .filter(|number| (minimum..=maximum).contains(number))
        .ok_or_else(|| RecordError::InvalidSize {
            line,
            key: key.to_string(),
            value: value.to_string(),
        })
}

/// 棋譜を標準のテキストへ変換する．辺は常に «左・上の点が先» で書く．
pub fn to_text(record: &Record) -> String {
    let first = match record.first {
        Side::Human => "human",
        Side::Cpu => "cpu",
    };
    let mut text = format!(
        "# rs-dots-and-boxes record v1\ncols  = {}\nrows  = {}\nfirst = {first}\n",
        record.size.cols, record.size.rows
    );
    if let Some(name) = record.names[0].as_deref() {
        text.push_str(&format!("human = {name}\n"));
    }
    if let Some(name) = record.names[1].as_deref() {
        text.push_str(&format!("cpu   = {name}\n"));
    }
    text.push('\n');
    for &edge in &record.moves {
        text.push_str(&edge_name(record.size, edge));
        text.push('\n');
    }
    text
}
