//! 画面とテキスト出力に用いる日本語・英語の文言．

use std::fmt::Display;

use crate::graphics::GraphicsReason;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Ja,
}

impl Lang {
    pub fn toggle(self) -> Self {
        match self {
            Self::En => Self::Ja,
            Self::Ja => Self::En,
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("en") {
            Some(Self::En)
        } else if value.eq_ignore_ascii_case("ja") {
            Some(Self::Ja)
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Ja => "日本語",
        }
    }

    pub fn default_human_name(self) -> &'static str {
        match self {
            Self::En => "You",
            Self::Ja => "あなた",
        }
    }

    pub fn default_cpu_name(self) -> &'static str {
        "CPU"
    }

    /// 閉じた箱の中央の印（あなた・CPU）．
    pub fn box_mark(self, human: bool) -> &'static str {
        match (self, human) {
            (Self::En, true) => "Y",
            (Self::Ja, true) => "自",
            (_, false) => "C",
        }
    }

    pub fn drew(self, name: &str, edge: &str, closed: u8) -> String {
        match (self, closed) {
            (Self::En, 0) => format!("{name} drew {edge}"),
            (Self::En, 1) => format!("{name} drew {edge}, +1 box"),
            (Self::En, _) => format!("{name} drew {edge}, +{closed} boxes"),
            (Self::Ja, 0) => format!("{name}が {edge} を引きました"),
            (Self::Ja, _) => format!("{name}が {edge} で {closed} 箱"),
        }
    }

    pub fn showing_move(self, position: usize) -> String {
        match self {
            Self::En => format!("Showing move {position}"),
            Self::Ja => format!("{position} 手目を表示しています"),
        }
    }

    pub fn winner(self, name: &str) -> String {
        match self {
            Self::En => format!("{name} wins"),
            Self::Ja => format!("{name} の勝ち"),
        }
    }

    pub fn record_saved(self, path: &str) -> String {
        match self {
            Self::En => format!("Record saved: {path}"),
            Self::Ja => format!("棋譜を保存しました: {path}"),
        }
    }

    pub fn record_save_failed(self, error: impl Display) -> String {
        match self {
            Self::En => format!("Failed to save record: {error}"),
            Self::Ja => format!("棋譜の保存に失敗しました: {error}"),
        }
    }

    pub fn resize(self, min_width: u16, min_height: u16, width: u16, height: u16) -> String {
        match self {
            Self::En => format!("Resize the terminal to at least {min_width}x{min_height} (currently {width}x{height})"),
            Self::Ja => format!("端末を {min_width}x{min_height} 以上に広げてください (現在 {width}x{height})"),
        }
    }

    pub fn replay_progress(self, position: usize, total: usize) -> String {
        match self {
            Self::En => format!("Move {position}/{total}"),
            Self::Ja => format!("手数 {position}/{total}"),
        }
    }

    pub fn turn(self, name: &str, color: &str) -> String {
        match self {
            Self::En if name == self.default_human_name() => format!("Your turn ({color})"),
            Self::En => format!("{name}'s turn ({color})"),
            Self::Ja => format!("{name}の番（{color}）"),
        }
    }

    pub fn stats(self, wins: u32, losses: u32, draws: u32) -> String {
        match self {
            Self::En => format!(" Wins {wins} Losses {losses} Draws {draws}"),
            Self::Ja => format!(" 勝 {wins}  敗 {losses}  分 {draws}"),
        }
    }

    pub fn moves_count(self, count: usize) -> String {
        match self {
            Self::En => format!("Moves {count}"),
            Self::Ja => format!("手数 {count}"),
        }
    }

    /// 得点 `You 3 – CPU 2`．
    pub fn score(self, first_name: &str, first: usize, second_name: &str, second: usize) -> String {
        format!("{first_name} {first} – {second_name} {second}")
    }

    pub fn remaining_boxes(self, count: usize) -> String {
        format!("{} {count}", Msg::BoxesLeft.text(self))
    }

    /// `replay --print` の 1 手．閉じた箱の数を `(+1)` のように添える．
    pub fn move_line(self, index: usize, name: &str, edge: &str, closed: u8) -> String {
        let closed = if closed > 0 { format!(" (+{closed})") } else { String::new() };
        match self {
            Self::En => format!("Move {index}: {name} {edge}{closed}"),
            Self::Ja => format!("手数 {index}: {name} {edge}{closed}"),
        }
    }

    pub fn winner_line(self, name: &str) -> String {
        match self {
            Self::En => format!("Winner: {name}"),
            Self::Ja => format!("勝者: {name}"),
        }
    }

    pub fn final_score_line(self, score: &str) -> String {
        match self {
            Self::En => format!("Score: {score}"),
            Self::Ja => format!("得点: {score}"),
        }
    }

    /// 評価の欄の «点 + 長い鎖» の行．
    pub fn parity_line(self, dots: usize, long_chains: usize, total: usize, even: bool) -> String {
        let parity = if even { Msg::Even.text(self) } else { Msg::Odd.text(self) };
        match self {
            Self::En => format!("Dots+long: {dots}+{long_chains}={total} {parity}"),
            Self::Ja => format!("点+長い鎖: {dots}+{long_chains}={total} {parity}"),
        }
    }

    /// 評価の欄の «どちらに有利か（目安）» の行．
    pub fn parity_guide(self, name: &str, first: bool) -> String {
        let order = if first {
            Msg::FirstPlayer.text(self)
        } else {
            Msg::SecondPlayer.text(self)
        };
        match self {
            Self::En => format!("guide: {order} ({name})"),
            Self::Ja => format!("目安: {order}（{name}）有利"),
        }
    }

    /// 結果のカードの通算成績（短い形）．
    pub fn compact_stats(self, wins: u32, losses: u32, draws: u32) -> String {
        match self {
            Self::En => format!("W{wins} L{losses} D{draws}"),
            Self::Ja => format!("{wins}勝 {losses}敗 {draws}分"),
        }
    }

    /// 結果のカードの難しさ．
    pub fn difficulty_card(self, label: &str) -> String {
        format!("{} {label}", Msg::Difficulty.text(self))
    }

    /// 結果の枠の盤の大きさ．
    pub fn board_card(self, cols: usize, rows: usize) -> String {
        format!("{} {cols}×{rows}", Msg::Board.text(self))
    }
}

macro_rules! messages {
    ($($name:ident => ($en:expr, $ja:expr $(,)?),)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Msg {
            $($name,)*
        }

        impl Msg {
            /// 全ての文言（網羅のテスト用）．
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            pub fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $(
                        (Self::$name, Lang::En) => $en,
                        (Self::$name, Lang::Ja) => $ja,
                    )*
                }
            }
        }
    };
}

messages! {
    TitleSubtitle => ("Dots and Boxes — 2×2 to 5×5 boxes, analysis and record replay", "ターミナル点と箱 — 2×2〜5×5 の盤・解析・棋譜再生"),
    StartGame => ("Start game", "ゲーム開始"),
    Difficulty => ("Difficulty", "難易度"),
    First => ("First player", "先手"),
    BoardSize => ("Board (boxes)", "盤（箱の数）"),
    Language => ("Language", "言語"),
    Quit => ("Quit", "終了"),
    Settings => ("Settings", "設定"),
    StartPrompt => ("Press Enter / Space to start", "Enter / Space で開始"),
    Blue => ("Blue", "青"),
    Red => ("Red", "赤"),
    Easy => ("Easy", "やさしい"),
    Normal => ("Normal", "ふつう"),
    Strong => ("Strong", "つよい"),
    RecordStart => ("Start of record", "棋譜の先頭です"),
    EdgeTaken => ("Edge already drawn", "その辺は引き済みです"),
    HumanTurn => ("Your turn — pick an edge", "あなたの番です"),
    HumanAgain => ("Box closed — move again", "箱を閉じました．もう 1 本"),
    CpuThinking => ("CPU is thinking", "CPU が考えています"),
    CpuAgain => ("CPU took a box, again", "CPU が取って続けます"),
    CpuAnalyzing => ("CPU is analysing the board…", "CPU が盤を解析しています…"),
    HumanWins => ("You win!", "あなたの勝ち！"),
    CpuWins => ("CPU wins", "CPU の勝ち"),
    Draw => ("Draw", "引き分け"),
    EndOfRecord => ("End of record", "棋譜の終わり"),
    ResultDraw => ("Result: draw", "結果: 引き分け"),
    EndUnfinished => ("Record ended (unfinished)", "棋譜終了（未終局）"),
    Paused => ("Paused", "一時停止"),
    Playing => ("Playing", "再生中"),
    Finished => ("Finished", "再生終了"),
    Speed => ("Speed", "速度"),
    Board => ("Board", "盤"),
    Hint => ("Hint", "ヒント"),
    HintThinking => ("Calculating hint…", "ヒントを計算中…"),
    HintBest => ("Best edges are flashing", "最善の辺を点滅中"),
    Analyzing => ("Analyzing…", "解析中…"),
    Status => ("Status", "状況"),
    SessionScore => ("Session score", "通算成績"),
    MoveLog => ("Move log", "棋譜"),
    Score => ("Score", "得点"),
    BoxesLeft => ("Boxes left", "残りの箱"),
    PlayPause => ("Play/Pause", "再生/停止"),
    PreviousNext => ("Prev/Next", "前/次"),
    BeginningEnd => ("Start/End", "最初/最後"),
    Evaluation => ("Evaluation", "評価"),
    NewGame => ("New game", "新しい対局"),
    Save => ("Save", "保存"),
    Title => ("Title", "タイトル"),
    ArrowKeys => ("Arrows", "矢印"),
    EdgeSelect => ("Select edge", "辺を選ぶ"),
    Orientation => ("Horiz/Vert", "縦横"),
    DrawEdge => ("Draw", "引く"),
    New => ("New", "新規"),
    Back => ("Back", "戻る"),
    End => ("Exit", "終了"),
    Cursor => ("Cursor", "カーソル"),
    Best => ("Best", "最善"),
    AlreadyDrawn => ("drawn", "引き済み"),
    Chains => ("Chains", "鎖"),
    Loops => ("Loops", "ループ"),
    Capturable => ("take", "取れる"),
    NoChains => ("none", "なし"),
    Even => ("even", "偶数"),
    Odd => ("odd", "奇数"),
    FirstPlayer => ("first", "先手"),
    SecondPlayer => ("second", "後手"),
    About => ("About", "このゲームについて"),
    AboutDescription => (
        "Dots and Boxes in your terminal: draw edges, close boxes, read the analysis.",
        "ターミナルで遊ぶ点と箱．辺を引いて箱を閉じ，解析を見ながら対局できます．",
    ),
    AboutRules => ("Rules", "ルール"),
    AboutRuleDraw => (
        "Take turns drawing one edge between two neighbouring dots.",
        "交代で，隣り合う 2 点の間に辺を 1 本引きます．",
    ),
    AboutRuleBox => (
        "Close the fourth side of a box to take it and move again. Most boxes wins.",
        "箱の 4 辺目を引くとその箱を取り，もう 1 本引けます．箱の多い方の勝ち．",
    ),
    AboutEvaluation => ("Evaluation (e)", "評価 (e)"),
    AboutEvalValue => (
        "+n / -n: final margin for the side to move after that edge (? = estimate).",
        "+n / -n: その辺を引いた後の最終の得点差 (手番の側から)．? は推定．",
    ),
    AboutEvalColors => (
        "Undrawn edges: green best, yellow same result, red a worse result.",
        "引いていない辺の色: 緑 最善，黄 勝敗は同じ，赤 勝敗が悪くなる．",
    ),
    AboutEvalChains => (
        "Chains (3+ boxes are long) and loops; the long chain rule is only a guide.",
        "鎖 (3 箱以上が長い鎖) とループ．長い鎖の規則は目安です．",
    ),
    AboutEvalSolved => (
        "Up to 24 edges (3×3 and smaller): solved exactly; larger boards: searched.",
        "辺 24 本以下の盤 (3×3 以下) は全解析の理論値，それより大きい盤は探索の推定．",
    ),
    AboutDifficulty => ("Difficulty", "難しさ"),
    AboutEasy => (
        "Easy: takes every box it can, avoids giving boxes, then gives the fewest.",
        "やさしい: 取れる箱は取り，渡さない辺を選び，無ければ渡す箱が最少の辺．",
    ),
    AboutNormal => (
        "Normal: best edge 70% of the time on solved boards; 6-move search otherwise.",
        "ふつう: 全解析の盤では 70% で最善手．大きい盤は 6 手先まで探索．",
    ),
    AboutStrong => (
        "Strong: perfect on solved boards; a 1-second search on larger ones.",
        "つよい: 全解析の盤では完全に最善．大きい盤は 1 秒の探索．",
    ),
    AboutControls => ("Controls", "操作"),
    AboutControlPlay => (
        "Arrows edge  Tab horiz/vert  Enter draw  h hint  e evaluation  s save",
        "矢印 辺  Tab 縦横  Enter 引く  h ヒント  e 評価  s 棋譜を保存",
    ),
    AboutControlGame => ("n new game   t / Esc title   q quit", "n 新しい対局   t / Esc タイトルへ   q 終了"),
    AboutControlTitle => (
        "Title: d difficulty  f first  z board size  l language  a About",
        "タイトル: d 難易度  f 先手  z 盤の大きさ  l 言語  a このゲームについて",
    ),
    AboutVersion => ("Version", "バージョン"),
    AboutRepository => ("Repository", "リポジトリ"),
    AboutBack => ("Esc / a / q: back to the title", "Esc / a / q: タイトルへ戻る"),
    GraphicsDisabled => ("image output is switched off by --graphics off", "--graphics off で画像の出力を止めています"),
    GraphicsNotTerminal => ("standard input or output is not connected to a terminal", "標準入力または標準出力が端末につながっていません"),
    GraphicsMultiplexerAuto => (
        "auto shows no images under tmux or screen; name a protocol with --graphics",
        "tmux や screen の中では auto で画像を出しません．--graphics で方式を指定してください",
    ),
    GraphicsDetected => ("found by querying the terminal:", "端末への問い合わせで判定:"),
    GraphicsExplicit => ("selected with --graphics", "を --graphics で選んでいます"),
    GraphicsExplicitWindowSize => (
        "the selected protocol uses a cell size worked out from the window size",
        "選んだ方式で，ウィンドウの大きさから割り出した 1 セルの画素数を使います",
    ),
    GraphicsNoImageProtocol => ("the terminal replied, but it offers no image protocol", "端末から応答はありましたが，画像方式には対応していません"),
    GraphicsQueryUnavailable => ("the terminal gave no reply to the image capability query", "画像機能の問い合わせに端末が答えませんでした"),
    GraphicsMissingCellSize => ("the cell size in pixels could not be determined", "1 セルの画素数を求められませんでした"),
    GraphicsModeLabel => ("Protocol", "方式"),
    GraphicsCellPixelsLabel => ("Cell size", "セルの画素数"),
    GraphicsReasonLabel => ("Reason", "理由"),
    Yes => ("yes", "あり"),
    No => ("no", "なし"),
    GraphicsDemoHint => ("Press any key to return", "何かキーを押すと戻ります"),
    GraphicsUnavailable => ("Images are not shown", "画像は表示しません"),
    BackOne => ("Back one", "1 手戻る"),
    Beginning => ("Start", "先頭へ"),
    Solved => ("solved:", "理論値:"),
    Estimate => ("estimate:", "推定:"),
    TrailWin => ("win", "勝ち"),
    TrailDraw => ("draw", "引分"),
    TrailLoss => ("loss", "負け"),
    Ahead => ("ahead", "優勢"),
    TrailEven => ("even", "互角"),
    Behind => ("behind", "劣勢"),
    Blunder => ("blunder", "悪手"),
    Blunders => ("Blunders", "悪手の数"),
}

/// 画像方式の判定理由（[`GraphicsReason`]）を英日の文言にする．共通 crate は文言を持たない．
pub trait GraphicsReasonText {
    fn text(self, lang: Lang) -> String;
}

impl GraphicsReasonText for GraphicsReason {
    fn text(self, lang: Lang) -> String {
        match self {
            Self::Disabled => Msg::GraphicsDisabled.text(lang).to_owned(),
            Self::NotTerminal => Msg::GraphicsNotTerminal.text(lang).to_owned(),
            Self::MultiplexerAuto => Msg::GraphicsMultiplexerAuto.text(lang).to_owned(),
            Self::Detected(mode) => format!("{} {mode}", Msg::GraphicsDetected.text(lang)),
            Self::Explicit(mode) => format!("{mode} {}", Msg::GraphicsExplicit.text(lang)),
            Self::ExplicitWithWindowSize => Msg::GraphicsExplicitWindowSize.text(lang).to_owned(),
            Self::NoImageProtocol => Msg::GraphicsNoImageProtocol.text(lang).to_owned(),
            Self::QueryUnavailable => Msg::GraphicsQueryUnavailable.text(lang).to_owned(),
            Self::MissingCellSize(mode) => format!("{mode}: {}", Msg::GraphicsMissingCellSize.text(lang)),
        }
    }
}
