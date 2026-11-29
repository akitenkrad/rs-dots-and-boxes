//! 画面遷移，入力，アニメーション，全解析の表の計算と別スレッドの探索の状態管理．

use std::cell::{Cell as StdCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::ai::{self, Difficulty, Rng};
use crate::analysis::{Evaluator, TrailPoint, evaluation_trail_with};
use crate::game::{BoardSize, Edge, Game, Outcome, Side, edge_name};
use crate::graphics::{GraphicsDetection, TerminalPixelSize, update_cell_pixels};
use crate::i18n::{Lang, Msg};
use crate::record::{EXTENSION, Record, to_text};
use crate::search::{SearchLimits, SearchResult, search};
use crate::solver::{self, Table};
use crate::ui::board_image::BoardImageCache;
use crate::ui::result_image::ResultImageCache;
use crate::ui::title_image::TitleImageCache;

/// CPU が手番の最初の辺を選ぶまでの間．
pub const CPU_THINK: Duration = Duration::from_millis(650);
/// CPU が選んだ辺を見せてから引くまでの間（続けて引くときは 1 手ごとにこの間を置く）．
pub const CPU_SHOW: Duration = Duration::from_millis(450);
/// 大きい盤の評価の欄とヒントの探索の時間．
pub const ANALYSIS_TIME: Duration = Duration::from_millis(750);
/// 辺が伸びるアニメーション．
pub const EDGE_ANIMATION: Duration = Duration::from_millis(200);
/// 箱が塗られるアニメーション．
pub const FILL_ANIMATION: Duration = Duration::from_millis(250);
/// タイトルの `z` で順に切り替える盤の大きさ（箱の数）．
pub const BOARD_PRESETS: [(usize, usize); 7] = [(3, 3), (2, 2), (3, 2), (4, 3), (4, 4), (5, 4), (5, 5)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    About,
    Playing,
    GameOver,
}

pub enum Mode {
    Normal,
    Replay(ReplayState),
}

pub struct ReplayState {
    pub record: Record,
    pub position: usize,
    pub paused: bool,
    pub interval: Duration,
    pub exit_on_end: bool,
    next_advance_at: Instant,
}

/// 引いたばかりの辺のアニメーション（辺が伸び，閉じた箱が塗られる）．
#[derive(Clone, Debug)]
pub struct Stroke {
    pub edge: usize,
    pub by: Side,
    /// この辺で閉じた箱．
    pub closed: Vec<usize>,
    pub started: Instant,
}

impl Stroke {
    pub fn duration(&self) -> Duration {
        if self.closed.is_empty() {
            EDGE_ANIMATION
        } else {
            EDGE_ANIMATION + FILL_ANIMATION
        }
    }

    /// 辺の伸び（0〜1）．
    pub fn edge_progress(&self) -> f32 {
        (self.started.elapsed().as_secs_f32() / EDGE_ANIMATION.as_secs_f32()).min(1.0)
    }

    /// 箱の塗り（0〜1）．辺が伸びきってから始まる．
    pub fn fill_progress(&self) -> f32 {
        let elapsed = self.started.elapsed().saturating_sub(EDGE_ANIMATION);
        (elapsed.as_secs_f32() / FILL_ANIMATION.as_secs_f32()).min(1.0)
    }

    pub fn finished(&self) -> bool {
        self.started.elapsed() >= self.duration()
    }
}

#[derive(Clone, Debug)]
pub struct CpuTurn {
    pub edge: Option<usize>,
    pub started: Instant,
    pub showing: bool,
    /// 箱を閉じて続けて引く手か（考える間を置かずに見せる）．
    pub continuing: bool,
    shown_at: Option<Instant>,
}

/// 全解析の表の状態．
#[derive(Clone, Debug)]
pub enum TableState {
    /// 全解析の対象でない盤（辺が 24 本より多い）．
    Unsolvable,
    /// 別スレッドで作っている（盤の大きさ）．
    Solving(BoardSize),
    Ready(Arc<Table>),
}

/// 辺ごとの評価．値は «その辺を引いた後，双方最善のときの最終の得点差»（`mover` の側から見て）．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeEvaluation {
    pub mover: Side,
    pub values: Vec<Option<i32>>,
    /// 全解析の表の値か，探索が読み切った値か（`false` なら推定で，画面では `?` を付ける）．
    pub exact: Vec<bool>,
}

impl EdgeEvaluation {
    /// 全解析の表から．
    pub fn from_table(game: &Game, table: &Table) -> Self {
        let current = game.score_diff(game.to_move);
        let values = (0..game.size.edges())
            .map(|edge| (!game.is_drawn(edge)).then(|| current + table.move_value(game.drawn(), edge)))
            .collect::<Vec<_>>();
        let exact = values.iter().map(Option::is_some).collect();
        Self {
            mover: game.to_move,
            values,
            exact,
        }
    }

    /// 探索の結果から．
    pub fn from_search(game: &Game, result: &SearchResult) -> Self {
        let current = game.score_diff(game.to_move);
        Self {
            mover: game.to_move,
            values: result.values.iter().map(|value| value.map(|value| current + value)).collect(),
            exact: result.exact.clone(),
        }
    }

    pub fn best_value(&self) -> Option<i32> {
        self.values.iter().flatten().copied().max()
    }

    pub fn best_edges(&self) -> Vec<usize> {
        let Some(best) = self.best_value() else {
            return Vec::new();
        };
        self.values
            .iter()
            .enumerate()
            .filter_map(|(edge, value)| (*value == Some(best)).then_some(edge))
            .collect()
    }

    /// 全ての値が読み切ったものか．
    pub fn is_exact(&self) -> bool {
        self.values.iter().zip(&self.exact).all(|(value, exact)| value.is_none() || *exact)
    }

    /// 辺の色分け．
    pub fn class(&self, edge: usize) -> Option<EdgeClass> {
        let value = self.values.get(edge).copied().flatten()?;
        let best = self.best_value()?;
        Some(if value == best {
            EdgeClass::Best
        } else if value.signum() == best.signum() {
            EdgeClass::SameResult
        } else {
            EdgeClass::WorseResult
        })
    }
}

/// 評価の欄の辺の色分け: 最善（緑）・最善より悪いが勝敗の区分は同じ（黄）・区分が悪くなる（赤）．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeClass {
    Best,
    SameResult,
    WorseResult,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Analysis {
    Idle,
    /// 全解析の表ができるのを待っている．
    WaitingForTable {
        for_hint: bool,
    },
    Thinking {
        job_id: u64,
        for_hint: bool,
    },
    Ready(EdgeEvaluation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hint {
    None,
    Thinking,
    Edges { edges: Vec<usize>, value: i32, exact: bool },
}

/// 結果画面の評価の推移の帯の値．どの対局・どの側から見た値かを持つ．
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrailData {
    pub size: BoardSize,
    pub first: Side,
    /// 引いた辺．
    pub moves: Vec<usize>,
    /// どちらの側から見た値か．
    pub perspective: Side,
    /// 推定（深さ固定の探索）か．`false` なら全解析の理論値．
    pub estimate: bool,
    pub points: Vec<TrailPoint>,
}

/// 結果画面の帯の状態．推定（と表がまだ無い全解析の盤）は別スレッドで求め，その間は «解析中…» を出す．
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultTrail {
    /// まだ求めていない（終局していない，または位置が変わって捨てた）．
    Idle,
    /// 別スレッドで求めている．
    Solving,
    Ready(TrailData),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub glyph: char,
    pub color: (u8, u8, u8),
}

/// カーソルを動かす向き．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

enum WorkerMessage {
    Table {
        size: BoardSize,
        table: Arc<Table>,
    },
    Cpu {
        generation: u64,
        edge: Option<usize>,
    },
    Analysis {
        generation: u64,
        job_id: u64,
        for_hint: bool,
        evaluation: EdgeEvaluation,
    },
    Trail {
        job: u64,
        trail: TrailData,
    },
}

pub struct App {
    pub lang: Lang,
    pub mode: Mode,
    pub screen: Screen,
    pub game: Game,
    pub difficulty: Difficulty,
    pub first: Side,
    /// カーソルのある辺．
    pub cursor: usize,
    pub show_evaluation: bool,
    pub analysis: Analysis,
    pub hint: Hint,
    pub message: String,
    pub stroke: Option<Stroke>,
    pub cpu: Option<CpuTurn>,
    pub table: TableState,
    pub particles: Vec<Particle>,
    pub frame: u64,
    pub game_over_at: Option<Instant>,
    pub stats: Stats,
    pub should_quit: bool,
    /// 端末画像方式の判定結果．画像を使えるときは盤の点・辺・箱とタイトルロゴを画像で描く．
    pub graphics: GraphicsDetection,
    /// 盤の画像と protocol のキャッシュ（描画は `&App` で行うので `RefCell`）．
    pub board_images: RefCell<BoardImageCache>,
    /// タイトルロゴの画像と protocol のキャッシュ．
    pub title_images: RefCell<TitleImageCache>,
    /// 結果画面の画像（最終局面の縮図と評価の推移の帯）と protocol のキャッシュ．
    pub result_images: RefCell<ResultImageCache>,
    /// この対局でヒントを求めた回数（通常の対局だけ）．
    pub hints_used: u32,
    /// 結果画面の帯の状態．
    pub result_trail: ResultTrail,
    trail_job: u64,
    trail_requests: StdCell<usize>,
    record_dir: PathBuf,
    rng: Rng,
    generation: u64,
    next_job_id: u64,
    worker_tx: Sender<WorkerMessage>,
    worker_rx: Receiver<WorkerMessage>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self::with_size(BoardSize::default())
    }

    pub fn with_size(size: BoardSize) -> Self {
        let (worker_tx, worker_rx) = mpsc::channel();
        Self {
            lang: Lang::default(),
            mode: Mode::Normal,
            screen: Screen::Title,
            game: Game::new(size, Side::Human),
            difficulty: Difficulty::Normal,
            first: Side::Human,
            cursor: initial_cursor(size),
            show_evaluation: false,
            analysis: Analysis::Idle,
            hint: Hint::None,
            message: String::new(),
            stroke: None,
            cpu: None,
            table: TableState::Unsolvable,
            particles: Vec::new(),
            frame: 0,
            game_over_at: None,
            stats: Stats::default(),
            should_quit: false,
            graphics: GraphicsDetection::default(),
            board_images: RefCell::new(BoardImageCache::new()),
            title_images: RefCell::new(TitleImageCache::new()),
            result_images: RefCell::new(ResultImageCache::new()),
            hints_used: 0,
            result_trail: ResultTrail::Idle,
            trail_job: 0,
            trail_requests: StdCell::new(0),
            record_dir: PathBuf::from("."),
            rng: Rng::seeded(),
            generation: 0,
            next_job_id: 0,
            worker_tx,
            worker_rx,
        }
    }

    pub fn with_lang(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self
    }

    /// 乱数の種を固定する（テスト用）．
    #[doc(hidden)]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.rng = Rng::from_seed(seed);
        self
    }

    pub fn new_replay(record: Record, interval: Duration, paused: bool, exit_on_end: bool, lang: Lang) -> Self {
        let game = record.game_at(0).expect("parsed record has an initial position");
        let mut app = Self::with_size(record.size).with_lang(lang);
        app.first = record.first;
        app.game = game;
        app.screen = Screen::Playing;
        app.message = Msg::RecordStart.text(lang).into();
        app.ensure_table();
        app.mode = Mode::Replay(ReplayState {
            record,
            position: 0,
            paused,
            interval,
            exit_on_end,
            next_advance_at: Instant::now() + interval,
        });
        app
    }

    pub fn set_record_dir(&mut self, directory: impl Into<PathBuf>) {
        self.record_dir = directory.into();
    }

    /// 起動時の画像方式の判定結果を受け取る．
    pub fn set_graphics_detection(&mut self, detection: GraphicsDetection) {
        self.graphics = detection;
        self.board_images.get_mut().clear();
        self.title_images.get_mut().clear();
        self.result_images.get_mut().clear();
    }

    /// 端末の大きさが変わったときに，1 セルの画素数を求め直す．
    pub fn update_graphics_cell_pixels(&mut self, size: TerminalPixelSize) {
        self.graphics.cell_pixels = update_cell_pixels(self.graphics.cell_pixels, size);
        // 端末の大きさか 1 セルの画素数が変わったので，盤とロゴの画像を作り直す．
        self.board_images.get_mut().clear();
        self.title_images.get_mut().clear();
        self.result_images.get_mut().clear();
    }

    pub fn replay(&self) -> Option<&ReplayState> {
        match &self.mode {
            Mode::Normal => None,
            Mode::Replay(replay) => Some(replay),
        }
    }

    fn replay_mut(&mut self) -> Option<&mut ReplayState> {
        match &mut self.mode {
            Mode::Normal => None,
            Mode::Replay(replay) => Some(replay),
        }
    }

    pub fn side_name(&self, side: Side) -> &str {
        match &self.mode {
            Mode::Normal => side.label(self.lang),
            Mode::Replay(replay) => replay.record.name(side, self.lang),
        }
    }

    pub fn human_can_act(&self) -> bool {
        matches!(self.mode, Mode::Normal)
            && self.screen == Screen::Playing
            && self.game.to_move == Side::Human
            && self.stroke.is_none()
            && self.cpu.is_none()
            && !self.game.is_over()
    }

    pub fn evaluation(&self) -> Option<&EdgeEvaluation> {
        match &self.analysis {
            Analysis::Ready(evaluation) => Some(evaluation),
            _ => None,
        }
    }

    /// 全解析の表（できていれば）．
    pub fn ready_table(&self) -> Option<&Arc<Table>> {
        match &self.table {
            TableState::Ready(table) if table.size == self.game.size => Some(table),
            _ => None,
        }
    }

    /// 全解析の表を求め始める（すでにあれば何もしない）．同じ大きさの盤はセッション中は使い回す．
    fn ensure_table(&mut self) {
        let size = self.game.size;
        if !size.solvable() {
            self.table = TableState::Unsolvable;
            return;
        }
        if self.ready_table().is_some() || matches!(self.table, TableState::Solving(solving) if solving == size) {
            return;
        }
        if solver::is_cached(size) {
            if let Some(table) = solver::table(size) {
                self.table = TableState::Ready(table);
            }
            return;
        }
        self.table = TableState::Solving(size);
        let sender = self.worker_tx.clone();
        std::thread::spawn(move || {
            if let Some(table) = solver::table(size) {
                let _ = sender.send(WorkerMessage::Table { size, table });
            }
        });
    }

    /// 全解析の表ができるまで待つ（テスト用）．`timeout` までにできれば `true`．
    #[doc(hidden)]
    pub fn wait_for_table(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.poll_workers();
            match self.table {
                TableState::Ready(_) => return true,
                TableState::Unsolvable => return false,
                TableState::Solving(_) if Instant::now() >= deadline => return false,
                TableState::Solving(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    /// 別スレッドの CPU・評価の結果を受け取るまで待つ（テスト用）．
    #[doc(hidden)]
    pub fn wait_for_workers(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll_workers();
            let cpu_pending = self.cpu.as_ref().is_some_and(|turn| turn.edge.is_none());
            let analysis_pending = matches!(self.analysis, Analysis::Thinking { .. } | Analysis::WaitingForTable { .. });
            if !cpu_pending && !analysis_pending {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// 結果画面の帯を見る側．通常の対局は人間の側，リプレイは先手の側．
    pub fn trail_perspective(&self) -> Side {
        match &self.mode {
            Mode::Normal => Side::Human,
            Mode::Replay(replay) => replay.record.first,
        }
    }

    /// 今の対局の帯の入力（盤・先手・引いた辺・見る側）．
    fn trail_input(&self) -> (BoardSize, Side, Vec<usize>, Side) {
        (
            self.game.size,
            self.game.first,
            self.game.history.iter().map(|step| step.edge).collect(),
            self.trail_perspective(),
        )
    }

    /// 結果画面の帯を求め始める（終局時に 1 回）．全解析の表がすでにある盤はこの場で表を引き，
    /// それ以外（推定の盤と，表がまだできていない全解析の盤）は別スレッドで求めて [`App::on_tick`] で受け取る．
    pub fn request_result_trail(&mut self) {
        self.trail_job = self.trail_job.wrapping_add(1);
        self.trail_requests.set(self.trail_requests.get() + 1);
        let (size, first, moves, perspective) = self.trail_input();
        if size.solvable() && solver::is_cached(size) {
            let evaluator = Evaluator::for_size(size);
            let points = evaluation_trail_with(&evaluator, size, first, &moves, perspective);
            self.result_trail = ResultTrail::Ready(TrailData {
                size,
                first,
                moves,
                perspective,
                estimate: false,
                points,
            });
            return;
        }
        self.result_trail = ResultTrail::Solving;
        let job = self.trail_job;
        let sender = self.worker_tx.clone();
        std::thread::spawn(move || {
            let evaluator = Evaluator::for_size(size);
            let points = evaluation_trail_with(&evaluator, size, first, &moves, perspective);
            let trail = TrailData {
                size,
                first,
                moves,
                perspective,
                estimate: evaluator.is_estimate(),
                points,
            };
            let _ = sender.send(WorkerMessage::Trail { job, trail });
        });
    }

    /// 帯をこの場で求める（テストと画面の書き出し用．別スレッドを使わない）．
    #[doc(hidden)]
    pub fn compute_result_trail_now(&mut self) {
        self.trail_job = self.trail_job.wrapping_add(1);
        self.trail_requests.set(self.trail_requests.get() + 1);
        let (size, first, moves, perspective) = self.trail_input();
        let evaluator = Evaluator::for_size(size);
        let points = evaluation_trail_with(&evaluator, size, first, &moves, perspective);
        self.result_trail = ResultTrail::Ready(TrailData {
            size,
            first,
            moves,
            perspective,
            estimate: evaluator.is_estimate(),
            points,
        });
    }

    /// 別スレッドの帯が届くまで待つ（テスト用）．`timeout` までに届けば `true`．
    #[doc(hidden)]
    pub fn wait_for_result_trail(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.poll_workers();
            if matches!(self.result_trail, ResultTrail::Ready(_)) {
                return true;
            }
            if !matches!(self.result_trail, ResultTrail::Solving) || Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// 帯を求め始めた回数（テスト用）．
    #[doc(hidden)]
    pub fn trail_request_count(&self) -> usize {
        self.trail_requests.get()
    }

    /// 求めている途中・求め終えた帯を捨てる（届いた古い計算の結果も受け取らない）．
    fn discard_result_trail(&mut self) {
        self.trail_job = self.trail_job.wrapping_add(1);
        self.result_trail = ResultTrail::Idle;
    }

    pub fn start(&mut self) {
        self.invalidate_jobs();
        self.mode = Mode::Normal;
        self.game = Game::new(self.game.size, self.first);
        self.cursor = initial_cursor(self.game.size);
        self.show_evaluation = false;
        self.hint = Hint::None;
        self.hints_used = 0;
        self.stroke = None;
        self.cpu = None;
        self.particles.clear();
        self.game_over_at = None;
        self.screen = Screen::Playing;
        self.ensure_table();
        self.update_message();
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        if ctrl_c {
            self.should_quit = true;
            self.invalidate_jobs();
            return;
        }
        // About では `q` も戻るキー（終了しない）．ほかのキーは受け付けない．
        if self.screen == Screen::About {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('a') | KeyCode::Char('q')) {
                self.screen = Screen::Title;
            }
            return;
        }
        if key.code == KeyCode::Char('q') {
            self.should_quit = true;
            self.invalidate_jobs();
            return;
        }
        if matches!(self.mode, Mode::Replay(_)) {
            if key.code == KeyCode::Esc {
                self.should_quit = true;
                self.invalidate_jobs();
            } else {
                self.on_replay_key(key.code);
            }
            return;
        }
        match self.screen {
            Screen::Title => self.on_title_key(key.code),
            Screen::About => unreachable!("About input is handled before screen-specific input"),
            Screen::Playing => self.on_play_key(key.code),
            Screen::GameOver => match key.code {
                KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('n') => self.start(),
                KeyCode::Char('t') | KeyCode::Esc => self.go_to_title(),
                KeyCode::Char('s') => self.save_record(),
                _ => {}
            },
        }
    }

    fn on_title_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::Char(' ') => self.start(),
            KeyCode::Char('d') => self.difficulty = self.difficulty.next(),
            KeyCode::Char('f') => self.first = self.first.other(),
            KeyCode::Char('l') => self.lang = self.lang.toggle(),
            KeyCode::Char('z') => self.cycle_size(),
            KeyCode::Char('a') => self.screen = Screen::About,
            _ => {}
        }
    }

    fn on_play_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('e') => {
                self.show_evaluation = !self.show_evaluation;
                if self.show_evaluation {
                    self.request_analysis(false);
                }
            }
            KeyCode::Char('s') => self.save_record(),
            KeyCode::Char('n') => self.start(),
            KeyCode::Char('t') | KeyCode::Esc => self.go_to_title(),
            _ if !self.human_can_act() => {}
            KeyCode::Up => self.cursor = move_cursor(self.game.size, self.cursor, Direction::Up),
            KeyCode::Down => self.cursor = move_cursor(self.game.size, self.cursor, Direction::Down),
            KeyCode::Left => self.cursor = move_cursor(self.game.size, self.cursor, Direction::Left),
            KeyCode::Right => self.cursor = move_cursor(self.game.size, self.cursor, Direction::Right),
            KeyCode::Tab => self.cursor = toggle_orientation(self.game.size, self.cursor),
            KeyCode::Home => self.cursor = row_end(self.game.size, self.cursor, false),
            KeyCode::End => self.cursor = row_end(self.game.size, self.cursor, true),
            KeyCode::Enter | KeyCode::Char(' ') => self.perform(self.cursor),
            KeyCode::Char('h') => {
                self.hints_used += 1;
                self.request_analysis(true);
            }
            _ => {}
        }
    }

    fn cycle_size(&mut self) {
        let current = (self.game.size.cols, self.game.size.rows);
        let next = BOARD_PRESETS
            .iter()
            .position(|&size| size == current)
            .map_or(0, |index| (index + 1) % BOARD_PRESETS.len());
        let (cols, rows) = BOARD_PRESETS[next];
        let size = BoardSize::new(cols, rows).expect("preset is valid");
        self.game = Game::new(size, self.first);
        self.cursor = initial_cursor(size);
    }

    /// 評価の欄・ヒントの値を求める．全解析の盤は表を引くだけ（表ができるまでは «解析中…»），
    /// 大きい盤は別スレッドで探索する．
    fn request_analysis(&mut self, for_hint: bool) {
        if self.game.is_over() {
            return;
        }
        self.hint = if for_hint { Hint::Thinking } else { Hint::None };
        match self.table.clone() {
            TableState::Ready(table) if table.size == self.game.size => {
                let evaluation = EdgeEvaluation::from_table(&self.game, &table);
                self.apply_analysis(for_hint, evaluation);
            }
            TableState::Solving(_) => self.analysis = Analysis::WaitingForTable { for_hint },
            _ => {
                self.next_job_id = self.next_job_id.wrapping_add(1);
                let job_id = self.next_job_id;
                let generation = self.generation;
                let game = self.game.clone();
                let sender = self.worker_tx.clone();
                self.analysis = Analysis::Thinking { job_id, for_hint };
                std::thread::spawn(move || {
                    let result = search(
                        &game,
                        SearchLimits {
                            max_depth: None,
                            time_limit: Some(ANALYSIS_TIME),
                        },
                    );
                    let evaluation = EdgeEvaluation::from_search(&game, &result);
                    let _ = sender.send(WorkerMessage::Analysis {
                        generation,
                        job_id,
                        for_hint,
                        evaluation,
                    });
                });
            }
        }
    }

    fn apply_analysis(&mut self, for_hint: bool, evaluation: EdgeEvaluation) {
        if for_hint {
            let edges = evaluation.best_edges();
            self.hint = match evaluation.best_value() {
                Some(value) => Hint::Edges {
                    exact: edges.iter().all(|&edge| evaluation.exact[edge]),
                    edges,
                    value,
                },
                None => Hint::None,
            };
        }
        self.analysis = Analysis::Ready(evaluation);
    }

    fn perform(&mut self, edge: usize) {
        if self.game.is_drawn(edge) {
            self.message = Msg::EdgeTaken.text(self.lang).into();
            return;
        }
        let by = self.game.to_move;
        let before = self.game.drawn();
        let Ok(closed) = self.game.play(edge) else {
            self.message = Msg::EdgeTaken.text(self.lang).into();
            return;
        };
        self.invalidate_jobs();
        let closed_boxes = self
            .game
            .geometry
            .boxes_of(edge)
            .filter(|&index| {
                let mask = self.game.geometry.box_masks[index];
                before & mask != mask && self.game.drawn() & mask == mask
            })
            .collect::<Vec<_>>();
        debug_assert_eq!(closed_boxes.len(), usize::from(closed));
        self.cursor = edge;
        self.hint = Hint::None;
        self.stroke = Some(Stroke {
            edge,
            by,
            closed: closed_boxes,
            started: Instant::now(),
        });
        self.message = self.lang.drew(self.side_name(by), &edge_name(self.game.size, edge), closed);
    }

    /// 手番の案内．箱を閉じて同じ側が続けるときはそれを伝える．
    fn update_message(&mut self) {
        let again = self.game.history.last().is_some_and(|step| step.closed > 0);
        self.message = match (self.game.to_move, again) {
            (Side::Human, false) => Msg::HumanTurn,
            (Side::Human, true) => Msg::HumanAgain,
            (Side::Cpu, false) => Msg::CpuThinking,
            (Side::Cpu, true) => Msg::CpuAgain,
        }
        .text(self.lang)
        .into();
    }

    pub fn on_tick(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.poll_workers();
        self.update_particles();
        // 終局の画面で帯をまだ求めていなければ求め始める（終局時に求め始めるので，ふつうは通らない）．
        if self.screen == Screen::GameOver && self.result_trail == ResultTrail::Idle {
            self.request_result_trail();
        }

        if self.screen == Screen::GameOver
            && self.replay().is_some_and(|replay| replay.exit_on_end)
            && self.game.is_over()
            && self.game_over_at.is_some_and(|at| at.elapsed() >= Duration::from_secs(3))
        {
            self.should_quit = true;
        }
        if self.screen != Screen::Playing {
            return;
        }
        if matches!(self.mode, Mode::Replay(_)) {
            self.on_replay_tick();
            return;
        }
        if let Some(stroke) = &self.stroke {
            if stroke.finished() {
                self.stroke = None;
                if self.game.is_over() {
                    self.finish_normal();
                } else {
                    self.update_message();
                }
            }
            return;
        }
        // 評価の欄を開いたまま手が進んだら，新しい局面の評価を求め直す．
        if self.show_evaluation && self.analysis == Analysis::Idle {
            self.request_analysis(false);
        }
        if self.game.to_move == Side::Cpu {
            self.cpu_tick();
        }
    }

    fn cpu_tick(&mut self) {
        if self.cpu.is_none() {
            // Normal・Strong は全解析の表ができるまで待つ（Easy は表を使わない）．
            if self.difficulty.uses_table() && matches!(self.table, TableState::Solving(_)) {
                self.message = Msg::CpuAnalyzing.text(self.lang).into();
                return;
            }
            self.spawn_cpu();
            return;
        }
        let Some(turn) = &mut self.cpu else {
            return;
        };
        let Some(edge) = turn.edge else {
            return;
        };
        let think = if turn.continuing { Duration::ZERO } else { CPU_THINK };
        if !turn.showing && turn.started.elapsed() >= think {
            turn.showing = true;
            turn.shown_at = Some(Instant::now());
            self.cursor = edge;
        } else if turn.showing && turn.shown_at.is_some_and(|at| at.elapsed() >= CPU_SHOW) {
            self.perform(edge);
        }
    }

    fn spawn_cpu(&mut self) {
        let game = self.game.clone();
        let difficulty = self.difficulty;
        let generation = self.generation;
        let seed = self.rng.next_u64();
        let table = self.ready_table().cloned();
        let sender = self.worker_tx.clone();
        let continuing = self.game.history.last().is_some_and(|step| step.side == Side::Cpu && step.closed > 0);
        self.update_message();
        self.cpu = Some(CpuTurn {
            edge: None,
            started: Instant::now(),
            showing: false,
            continuing,
            shown_at: None,
        });
        std::thread::spawn(move || {
            let edge = ai::choose(&game, difficulty, table.as_deref(), &mut Rng::from_seed(seed));
            let _ = sender.send(WorkerMessage::Cpu { generation, edge });
        });
    }

    fn poll_workers(&mut self) {
        while let Ok(message) = self.worker_rx.try_recv() {
            match message {
                WorkerMessage::Table { size, table } => {
                    if size == self.game.size {
                        self.table = TableState::Ready(table);
                        if let Analysis::WaitingForTable { for_hint } = self.analysis {
                            self.request_analysis(for_hint);
                        }
                    }
                }
                WorkerMessage::Cpu { generation, edge } if generation == self.generation => {
                    if let Some(turn) = &mut self.cpu {
                        turn.edge = edge;
                    }
                }
                WorkerMessage::Analysis {
                    generation,
                    job_id,
                    for_hint,
                    evaluation,
                } if generation == self.generation && matches!(self.analysis, Analysis::Thinking { job_id: expected, .. } if expected == job_id) => {
                    self.apply_analysis(for_hint, evaluation);
                }
                WorkerMessage::Trail { job, trail } if job == self.trail_job && self.result_trail == ResultTrail::Solving => {
                    self.result_trail = ResultTrail::Ready(trail);
                }
                _ => {}
            }
        }
    }

    fn invalidate_jobs(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.cpu = None;
        self.analysis = Analysis::Idle;
        self.discard_result_trail();
    }

    fn go_to_title(&mut self) {
        self.invalidate_jobs();
        self.stroke = None;
        self.screen = Screen::Title;
    }

    fn finish_normal(&mut self) {
        if self.screen == Screen::GameOver {
            return;
        }
        let Some(outcome) = self.game.outcome() else {
            return;
        };
        self.screen = Screen::GameOver;
        self.game_over_at = Some(Instant::now());
        // 結果画面の帯を終局時に一度だけ求め始める．
        self.request_result_trail();
        match outcome {
            Outcome::Win(Side::Human) => {
                self.stats.wins += 1;
                self.message = Msg::HumanWins.text(self.lang).into();
                for _ in 0..120 {
                    self.spawn_confetti(-0.5);
                }
            }
            Outcome::Win(Side::Cpu) => {
                self.stats.losses += 1;
                self.message = Msg::CpuWins.text(self.lang).into();
            }
            Outcome::Draw => {
                self.stats.draws += 1;
                self.message = Msg::Draw.text(self.lang).into();
            }
        }
    }

    fn on_replay_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(' ') => {
                let now = Instant::now();
                if let Some(replay) = self.replay_mut() {
                    replay.paused = !replay.paused;
                    replay.next_advance_at = now + replay.interval;
                }
            }
            KeyCode::Right | KeyCode::Char('l') if self.stroke.is_none() => self.replay_step_forward(),
            KeyCode::Left | KeyCode::Char('h') => {
                let position = self.replay().map_or(0, |state| state.position.saturating_sub(1));
                self.replay_go_to(position);
            }
            KeyCode::Home | KeyCode::Char('g') => self.replay_go_to(0),
            KeyCode::End | KeyCode::Char('G') => {
                let end = self.replay().map_or(0, |state| state.record.moves.len());
                self.replay_go_to(end);
            }
            KeyCode::Char('+') | KeyCode::Char('=') => self.change_replay_speed(true),
            KeyCode::Char('-') => self.change_replay_speed(false),
            KeyCode::Char('e') => {
                self.show_evaluation = !self.show_evaluation;
                if self.show_evaluation && !self.game.is_over() {
                    self.request_analysis(false);
                }
            }
            KeyCode::Char('t') => self.leave_replay_to_title(),
            _ => {}
        }
    }

    /// リプレイを抜けてタイトル画面へ移る．以後は通常の対局モードで，リプレイの状態は持ち越さない．
    fn leave_replay_to_title(&mut self) {
        self.invalidate_jobs();
        self.mode = Mode::Normal;
        self.screen = Screen::Title;
        // 棋譜から持ち込んだ盤の大きさと先手は，通常の起動の既定に戻す（rs-nim と同じ）．
        let size = BoardSize::default();
        self.first = Side::Human;
        self.game = Game::new(size, self.first);
        self.cursor = initial_cursor(size);
        self.show_evaluation = false;
        self.hint = Hint::None;
        self.hints_used = 0;
        self.stroke = None;
        self.particles.clear();
        self.game_over_at = None;
        self.message.clear();
        self.result_images.get_mut().clear();
        self.board_images.get_mut().clear();
    }

    fn change_replay_speed(&mut self, faster: bool) {
        const STEP: Duration = Duration::from_millis(250);
        const MINIMUM: Duration = Duration::from_millis(100);
        let now = Instant::now();
        if let Some(replay) = self.replay_mut() {
            replay.interval = if faster {
                replay.interval.saturating_sub(STEP).max(MINIMUM)
            } else {
                replay.interval.saturating_add(STEP)
            };
            replay.next_advance_at = now + replay.interval;
        }
    }

    fn replay_step_forward(&mut self) {
        let Some((position, edge)) = self
            .replay()
            .and_then(|state| state.record.moves.get(state.position).copied().map(|edge| (state.position, edge)))
        else {
            return;
        };
        self.perform(edge);
        if let Some(replay) = self.replay_mut() {
            replay.position = position + 1;
        }
    }

    fn replay_go_to(&mut self, position: usize) {
        let Some((position, game, interval, at_end)) = self.replay().map(|state| {
            let position = position.min(state.record.moves.len());
            let game = state.record.game_at(position).expect("replay position is valid");
            (position, game, state.interval, position == state.record.moves.len())
        }) else {
            return;
        };
        self.invalidate_jobs();
        self.game = game;
        self.cursor = self.game.last_edge().unwrap_or_else(|| initial_cursor(self.game.size));
        self.stroke = None;
        self.hint = Hint::None;
        self.particles.clear();
        self.game_over_at = None;
        self.screen = Screen::Playing;
        if let Some(replay) = self.replay_mut() {
            replay.position = position;
            replay.next_advance_at = Instant::now() + interval;
        }
        if at_end {
            self.finish_replay();
        } else if position == 0 {
            self.message = Msg::RecordStart.text(self.lang).into();
        } else {
            self.message = self.lang.showing_move(position);
        }
    }

    fn on_replay_tick(&mut self) {
        if self.show_evaluation && self.analysis == Analysis::Idle && self.stroke.is_none() && !self.game.is_over() {
            self.request_analysis(false);
        }
        if let Some(stroke) = &self.stroke {
            if !stroke.finished() {
                return;
            }
            self.stroke = None;
            let Some((at_end, interval)) = self.replay().map(|state| (state.position == state.record.moves.len(), state.interval)) else {
                return;
            };
            if at_end {
                self.finish_replay();
            } else if let Some(replay) = self.replay_mut() {
                replay.next_advance_at = Instant::now() + interval;
            }
            return;
        }
        let due = self
            .replay()
            .is_some_and(|state| !state.paused && Instant::now() >= state.next_advance_at);
        if due {
            if self.replay().is_some_and(|state| state.position == state.record.moves.len()) {
                self.finish_replay();
            } else {
                self.replay_step_forward();
            }
        }
    }

    fn finish_replay(&mut self) {
        self.screen = Screen::GameOver;
        self.game_over_at = Some(Instant::now());
        self.cpu = None;
        self.stroke = None;
        // 結果画面の帯を一度だけ求め始める（位置を動かせば捨てて，最後の局面に戻ったときに求め直す）．
        self.request_result_trail();
        self.message = match self.game.outcome() {
            Some(Outcome::Win(side)) => self.lang.winner(self.side_name(side)),
            Some(Outcome::Draw) => Msg::Draw.text(self.lang).into(),
            None => Msg::EndOfRecord.text(self.lang).into(),
        };
    }

    /// 今の対局の棋譜．
    pub fn record(&self) -> Record {
        Record {
            size: self.game.size,
            first: self.game.first,
            names: [None, None],
            moves: self.game.history.iter().map(|step| step.edge).collect(),
        }
    }

    fn save_record(&mut self) {
        if !matches!(self.mode, Mode::Normal) {
            return;
        }
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let path = self.record_dir.join(format!("dnb-{seconds}.{EXTENSION}"));
        self.message = match std::fs::write(&path, to_text(&self.record())) {
            Ok(()) => self.lang.record_saved(&display_path(&path)),
            Err(error) => self.lang.record_save_failed(error),
        };
    }

    fn spawn_confetti(&mut self, min_y: f32) {
        const COLORS: [(u8, u8, u8); 5] = [(120, 200, 255), (110, 220, 160), (245, 176, 65), (165, 150, 255), (255, 88, 110)];
        const GLYPHS: [char; 6] = ['*', '+', 'o', 'x', '%', '#'];
        let color = COLORS[self.rng.range(0, COLORS.len() - 1)];
        let glyph = GLYPHS[self.rng.range(0, GLYPHS.len() - 1)];
        let x = self.rng.unit();
        let y = min_y * self.rng.unit();
        let vx = (self.rng.unit() - 0.5) * 0.008;
        let vy = 0.004 + self.rng.unit() * 0.01;
        self.particles.push(Particle { x, y, vx, vy, glyph, color });
    }

    fn spawn_rain(&mut self) {
        let x = self.rng.unit();
        let vy = 0.01 + self.rng.unit() * 0.01;
        let glyph = if self.rng.chance(50) { '.' } else { ':' };
        self.particles.push(Particle {
            x,
            y: -0.05,
            vx: 0.0,
            vy,
            glyph,
            color: (90, 105, 140),
        });
    }

    fn update_particles(&mut self) {
        if self.screen == Screen::GameOver
            && matches!(self.mode, Mode::Normal)
            && self.game_over_at.is_some_and(|at| at.elapsed() < Duration::from_secs(4))
        {
            match self.game.outcome() {
                Some(Outcome::Win(Side::Human)) if self.particles.len() < 240 => {
                    for _ in 0..3 {
                        self.spawn_confetti(-0.05);
                    }
                }
                Some(Outcome::Win(Side::Cpu)) if self.particles.len() < 120 => self.spawn_rain(),
                _ => {}
            }
        } else if matches!(self.screen, Screen::Title | Screen::About) {
            self.particles.clear();
        }
        for particle in &mut self.particles {
            particle.vy += 0.0004;
            particle.x += particle.vx;
            particle.y += particle.vy;
            particle.vx *= 0.99;
        }
        self.particles.retain(|particle| particle.y < 1.05 && (-0.1..1.1).contains(&particle.x));
    }
}

/// 対局の最初のカーソル: 盤の中央に近い横の辺．
pub fn initial_cursor(size: BoardSize) -> usize {
    size.horizontal(size.rows / 2, (size.cols - 1) / 2)
}

/// 辺の中点（点と点の中点）を，点の間隔を 2 とした座標で表す．
pub fn edge_midpoint(size: BoardSize, edge: usize) -> (i32, i32) {
    match size.edge(edge) {
        Edge::Horizontal { row, col } => (2 * col as i32 + 1, 2 * row as i32),
        Edge::Vertical { row, col } => (2 * col as i32, 2 * row as i32 + 1),
    }
}

/// 矢印で «その向きにある最も近い辺» へ動く．順位は (1) 向きの方向の距離が短い (2) 横ずれが小さい
/// (3) 左・上を優先．ただし (3) は 2 回続けて押したときにまっすぐ進むように，今の辺の向きで入れ替える
/// （上下に動くときは横の辺から左，縦の辺から右．左右に動くときは縦の辺から上，横の辺から下）．
/// 例: 横の辺から `↓` で すぐ下の左の縦の辺へ，もう一度 `↓` でその下の横の辺へ（1 段下の同じ列）．
pub fn move_cursor(size: BoardSize, edge: usize, direction: Direction) -> usize {
    let (x, y) = edge_midpoint(size, edge);
    let horizontal = matches!(size.edge(edge), Edge::Horizontal { .. });
    let (dx, dy) = match direction {
        Direction::Up => (0, -1),
        Direction::Down => (0, 1),
        Direction::Left => (-1, 0),
        Direction::Right => (1, 0),
    };
    let vertical_move = dx == 0;
    // 横ずれが同じ候補のうち，負の側（左・上）を先にするか．
    let prefer_negative = if vertical_move { horizontal } else { !horizontal };
    (0..size.edges())
        .filter(|&candidate| candidate != edge)
        .filter_map(|candidate| {
            let (cx, cy) = edge_midpoint(size, candidate);
            let along = (cx - x) * dx + (cy - y) * dy;
            if along <= 0 {
                return None;
            }
            let lateral = if vertical_move { cx - x } else { cy - y };
            let side = if (lateral < 0) == prefer_negative { 0 } else { 1 };
            Some(((along, lateral.abs(), side), candidate))
        })
        .min()
        .map_or(edge, |(_, candidate)| candidate)
}

/// `Tab`: 同じ位置のまま横の辺と縦の辺を切り替える（横の辺 → その右下の縦の辺，縦の辺 → その右上の横の辺）．
pub fn toggle_orientation(size: BoardSize, edge: usize) -> usize {
    match size.edge(edge) {
        Edge::Horizontal { row, col } => size.vertical(row.min(size.rows - 1), col + 1),
        Edge::Vertical { row, col } => size.horizontal(row, col.min(size.cols - 1)),
    }
}

/// `Home` / `End`: 同じ行・同じ向きの端の辺へ．
pub fn row_end(size: BoardSize, edge: usize, end: bool) -> usize {
    match size.edge(edge) {
        Edge::Horizontal { row, .. } => size.horizontal(row, if end { size.cols - 1 } else { 0 }),
        Edge::Vertical { row, .. } => size.vertical(row, if end { size.cols } else { 0 }),
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
