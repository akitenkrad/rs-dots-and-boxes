//! 画面遷移と入力: タイトルの設定，辺を引く，CPU の連続手，全解析の表の計算中の «解析中…»，リプレイのキー．

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use rs_dots_and_boxes::ai::Difficulty;
use rs_dots_and_boxes::app::{Analysis, App, BOARD_PRESETS, EdgeEvaluation, Hint, Mode, ResultTrail, Screen, TableState};
use rs_dots_and_boxes::game::{BoardSize, Game, Side, parse_edge};
use rs_dots_and_boxes::i18n::{Lang, Msg};
use rs_dots_and_boxes::record::{self, Record};
use rs_dots_and_boxes::solver;

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::from(code));
}

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn edge(board: BoardSize, name: &str) -> usize {
    parse_edge(name, board).unwrap()
}

/// アニメーションが終わるまで時計を進める．
fn finish_stroke(app: &mut App) {
    if let Some(stroke) = &mut app.stroke {
        stroke.started = Instant::now() - Duration::from_secs(5);
    }
    app.on_tick();
}

fn perfect_record() -> Record {
    record::parse(include_str!("../../examples/records/perfect-3x3.dnbrec")).unwrap()
}

#[test]
fn title_settings_cycle_difficulty_first_and_board_presets() {
    let mut app = App::new();
    assert_eq!(app.game.size, size(3, 3));
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.difficulty, Difficulty::Strong);
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.difficulty, Difficulty::Easy);
    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.first, Side::Cpu);
    let mut seen = Vec::new();
    for _ in 0..BOARD_PRESETS.len() {
        press(&mut app, KeyCode::Char('z'));
        seen.push((app.game.size.cols, app.game.size.rows));
    }
    assert_eq!(seen, vec![(2, 2), (3, 2), (4, 3), (4, 4), (5, 4), (5, 5), (3, 3)]);
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.lang, Lang::Ja);
}

#[test]
fn drawing_an_edge_animates_and_a_drawn_edge_is_refused() {
    let mut app = App::new().with_lang(Lang::En);
    app.start();
    assert!(app.human_can_act());
    let cursor = app.cursor;
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.game.history.len(), 1);
    assert_eq!(app.game.history[0].edge, cursor);
    assert!(app.stroke.is_some());
    assert!(!app.human_can_act());
    finish_stroke(&mut app);
    assert!(app.stroke.is_none());
    assert_eq!(app.game.to_move, Side::Cpu);

    // 引き済みの辺にもカーソルは止まれるが，引けない．
    let mut app = App::new().with_lang(Lang::En);
    app.start();
    app.game.play(app.cursor).unwrap();
    app.game.play(edge(app.game.size, "a1-b1")).unwrap();
    assert_eq!(app.game.to_move, Side::Human);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.game.history.len(), 2);
    assert_eq!(app.message, Msg::EdgeTaken.text(Lang::En));
}

#[test]
fn closing_a_box_lets_the_human_move_again() {
    let board = size(2, 2);
    let mut app = App::with_size(board).with_lang(Lang::En);
    app.start();
    for name in ["a1-b1", "a1-a2", "b1-b2"] {
        app.game.play(edge(board, name)).unwrap();
    }
    // CPU の手番を飛ばして人の手番にする．
    app.game.play(edge(board, "c2-c3")).unwrap();
    assert_eq!(app.game.to_move, Side::Human);
    app.cursor = edge(board, "a2-b2");
    press(&mut app, KeyCode::Enter);
    finish_stroke(&mut app);
    assert_eq!(app.game.score(Side::Human), 1);
    assert_eq!(app.game.to_move, Side::Human);
    assert!(app.human_can_act());
    assert_eq!(app.message, Msg::HumanAgain.text(Lang::En));
}

#[test]
fn arrow_keys_tab_home_and_end_move_the_cursor() {
    let board = size(3, 3);
    let mut app = App::with_size(board);
    app.start();
    assert_eq!(app.cursor, edge(board, "b2-c2"));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.cursor, edge(board, "b2-b3"));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.cursor, edge(board, "b3-c3"));
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.cursor, edge(board, "c3-c4"));
    press(&mut app, KeyCode::Home);
    assert_eq!(app.cursor, edge(board, "a3-a4"));
    press(&mut app, KeyCode::End);
    assert_eq!(app.cursor, edge(board, "d3-d4"));
}

#[test]
fn cpu_keeps_moving_after_closing_a_box() {
    // CPU（Easy）が取れる箱が 2 つ続く局面: 2×2 の上の段が 2 箱の鎖で，左の箱は 3 辺が引かれている．
    let board = size(2, 2);
    let mut app = App::with_size(board).with_lang(Lang::En).with_seed(1);
    app.difficulty = Difficulty::Easy;
    app.first = Side::Cpu;
    app.start();
    app.game = Game::new(board, Side::Human);
    for name in ["a1-b1", "b1-c1", "a1-a2", "c1-c2", "a2-b2"] {
        app.game.play(edge(board, name)).unwrap();
    }
    assert_eq!(app.game.to_move, Side::Cpu);
    let before = app.game.history.len();
    let deadline = Instant::now() + Duration::from_secs(10);
    // 上の 2 箱を取るまで（CPU が 2 手続けて閉じるまで）時計を回す．
    while app.game.score(Side::Cpu) < 2 && Instant::now() < deadline {
        app.on_tick();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.game.score(Side::Cpu) >= 2, "{:?}", app.game.history);
    let cpu_moves = &app.game.history[before..];
    assert!(cpu_moves.iter().all(|step| step.side == Side::Cpu));
    assert!(cpu_moves.iter().filter(|step| step.closed > 0).count() >= 1);
}

#[test]
fn cpu_waits_for_the_table_on_normal_and_strong() {
    let board = size(3, 3);
    let mut app = App::with_size(board).with_lang(Lang::En);
    app.first = Side::Cpu;
    app.difficulty = Difficulty::Strong;
    app.start();
    app.table = TableState::Solving(board);
    app.on_tick();
    assert!(app.cpu.is_none());
    assert_eq!(app.message, Msg::CpuAnalyzing.text(Lang::En));

    // Easy は表を使わないので待たない．
    app.difficulty = Difficulty::Easy;
    app.on_tick();
    assert!(app.cpu.is_some());
}

#[test]
fn evaluation_waits_for_the_table_and_then_reads_it() {
    let board = size(3, 3);
    let mut app = App::with_size(board).with_lang(Lang::En);
    app.start();
    press(&mut app, KeyCode::Char('e'));
    assert!(app.show_evaluation);
    match app.table {
        TableState::Solving(_) => assert_eq!(app.analysis, Analysis::WaitingForTable { for_hint: false }),
        TableState::Ready(_) => assert!(matches!(app.analysis, Analysis::Ready(_))),
        TableState::Unsolvable => panic!("3x3 is solvable"),
    }
    assert!(app.wait_for_table(Duration::from_secs(60)));
    let Analysis::Ready(evaluation) = &app.analysis else {
        panic!("{:?}", app.analysis);
    };
    // 初期局面の最善値は −3（先手のあなたから見て），全て読み切り．
    assert_eq!(evaluation.best_value(), Some(-3));
    assert!(evaluation.is_exact());

    // ヒントは最善の辺を返す．
    press(&mut app, KeyCode::Char('h'));
    let Hint::Edges { edges, value, exact } = &app.hint else {
        panic!("{:?}", app.hint);
    };
    assert_eq!(*value, -3);
    assert!(*exact);
    let table = solver::table(board).unwrap();
    assert_eq!(edges, &table.best_moves(0));
    assert_eq!(app.hints_used, 1);
}

#[test]
fn evaluation_values_add_the_current_score_difference() {
    let board = size(2, 2);
    let table = solver::table(board).unwrap();
    let mut game = Game::new(board, Side::Human);
    for name in ["a1-b1", "a1-a2", "b1-b2", "a2-b2"] {
        game.play(edge(board, name)).unwrap();
    }
    // CPU が 1 箱を取って続ける局面．
    assert_eq!(game.to_move, Side::Cpu);
    assert_eq!(game.score_diff(Side::Cpu), 1);
    let evaluation = EdgeEvaluation::from_table(&game, &table);
    assert_eq!(evaluation.mover, Side::Cpu);
    assert_eq!(evaluation.best_value(), Some(1 + table.value(game.drawn())));
    assert_eq!(evaluation.values.len(), board.edges());
    for (candidate, value) in evaluation.values.iter().enumerate() {
        if game.is_drawn(candidate) {
            assert_eq!(*value, None);
        } else {
            assert_eq!(*value, Some(1 + table.move_value(game.drawn(), candidate)));
        }
    }
}

#[test]
fn large_boards_are_estimated_on_a_background_thread() {
    let board = size(4, 4);
    let mut app = App::with_size(board);
    app.start();
    assert!(matches!(app.table, TableState::Unsolvable));
    press(&mut app, KeyCode::Char('e'));
    assert!(matches!(app.analysis, Analysis::Thinking { .. }));
    app.wait_for_workers(Duration::from_secs(10));
    let Analysis::Ready(evaluation) = &app.analysis else {
        panic!("{:?}", app.analysis);
    };
    assert_eq!(evaluation.values.iter().flatten().count(), board.edges());
    // 新しい対局を始めると，古い結果は受け取らない．
    press(&mut app, KeyCode::Char('h'));
    app.start();
    app.wait_for_workers(Duration::from_millis(1_500));
    assert_eq!(app.analysis, Analysis::Idle);
    assert_eq!(app.hint, Hint::None);
}

#[test]
fn replay_navigation_matches_the_record() {
    let record = perfect_record();
    let mut app = App::new_replay(record.clone(), Duration::from_millis(200), true, false, Lang::En);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.replay().unwrap().position, 1);
    assert_eq!(app.game, record.game_at(1).unwrap());
    press(&mut app, KeyCode::Left);
    assert_eq!(app.game, record.game_at(0).unwrap());
    assert!(app.stroke.is_none());
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(app.game, record.game_at(record.moves.len()).unwrap());
    assert_eq!(app.screen, Screen::GameOver);
    assert_eq!(app.message, "Bob wins");
    press(&mut app, KeyCode::Char('g'));
    assert_eq!(app.game, record.game_at(0).unwrap());
    assert_eq!(app.screen, Screen::Playing);
    press(&mut app, KeyCode::End);
    assert_eq!(app.replay().unwrap().position, record.moves.len());
    press(&mut app, KeyCode::Home);
    assert_eq!(app.replay().unwrap().position, 0);
}

#[test]
fn replay_t_returns_to_the_title_with_the_normal_defaults() {
    let record = record::parse(include_str!("../../examples/records/standard-5x5.dnbrec")).unwrap();
    let mut app = App::new_replay(record, Duration::from_millis(200), true, false, Lang::En);
    app.first = Side::Cpu;
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Char('t'));
    assert!(matches!(app.mode, Mode::Normal));
    assert_eq!(app.screen, Screen::Title);
    assert_eq!(app.game.size, BoardSize::default());
    assert_eq!(app.first, Side::Human);
    assert!(app.game.history.is_empty());
    assert!(!app.should_quit);
    // その後は通常の対局が始められる．
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Playing);
    assert!(app.replay().is_none());
}

#[test]
fn replay_quits_with_esc_or_q() {
    for code in [KeyCode::Esc, KeyCode::Char('q')] {
        let mut app = App::new_replay(perfect_record(), Duration::from_millis(200), true, false, Lang::En);
        press(&mut app, code);
        assert!(app.should_quit, "{code:?}");
    }
}

#[test]
fn autoplay_advances_and_exit_on_end_quits_after_three_seconds() {
    let mut app = App::new_replay(perfect_record(), Duration::from_millis(60), false, true, Lang::En);
    app.on_tick();
    assert_eq!(app.replay().unwrap().position, 0);
    std::thread::sleep(Duration::from_millis(70));
    app.on_tick();
    assert_eq!(app.replay().unwrap().position, 1);
    assert!(app.stroke.is_some());
    press(&mut app, KeyCode::End);
    assert_eq!(app.screen, Screen::GameOver);
    app.game_over_at = Some(Instant::now() - Duration::from_secs(4));
    app.on_tick();
    assert!(app.should_quit);
}

#[test]
fn saving_writes_a_record_that_reads_back() {
    let directory = std::env::temp_dir().join(format!("rs-dots-and-boxes-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let mut app = App::new().with_lang(Lang::En);
    app.set_record_dir(&directory);
    app.start();
    app.game.play(edge(app.game.size, "a1-b1")).unwrap();
    app.game.play(edge(app.game.size, "b2-c2")).unwrap();
    press(&mut app, KeyCode::Char('s'));
    assert!(app.message.starts_with("Record saved: "), "{}", app.message);
    let path = app.message.trim_start_matches("Record saved: ").to_string();
    assert!(path.ends_with(".dnbrec"), "{path}");
    let saved = record::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, app.record());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn finished_game_counts_the_session_score() {
    let board = size(2, 2);
    let mut app = App::with_size(board).with_lang(Lang::En);
    app.start();
    // 最後の 1 本を残して人の手番にし，それを引いて終局させる．
    let mut game = Game::new(board, Side::Human);
    let order = [
        "a1-b1", "b1-c1", "a1-a2", "c1-c2", "a2-b2", "b2-c2", "a3-b3", "b1-b2", "b3-c3", "a2-a3", "c2-c3",
    ];
    for name in order {
        game.play(edge(board, name)).unwrap();
    }
    assert_eq!(game.to_move, Side::Human);
    app.game = game;
    app.cursor = edge(board, "b2-b3");
    press(&mut app, KeyCode::Enter);
    finish_stroke(&mut app);
    assert_eq!(app.screen, Screen::GameOver);
    assert_eq!(app.stats.draws, 1);
    assert_eq!(app.message, Msg::Draw.text(Lang::En));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.screen, Screen::Playing);
    assert!(app.game.history.is_empty());
}

/// 棋譜の最後の 1 手の手前まで進めた通常の対局（最後の手は人の手番）．
fn one_move_before_the_end(record: &Record) -> (App, usize) {
    let mut app = App::with_size(record.size).with_lang(Lang::En);
    app.first = record.first;
    app.start();
    app.game = record.game_at(record.moves.len() - 1).unwrap();
    assert_eq!(app.game.to_move, Side::Human);
    let last = *record.moves.last().unwrap();
    app.cursor = last;
    (app, last)
}

#[test]
fn result_band_of_a_solved_board_is_ready_at_the_end_of_the_game() {
    let record = perfect_record();
    // 表を先に作っておく（全解析の盤は表を引くだけなので，その場で求まる）．
    solver::table(record.size).unwrap();
    let mut record = record;
    // 最後の手を人が引くように，先手を入れ替えた同じ手順にする．
    if record.game_at(record.moves.len() - 1).unwrap().to_move != Side::Human {
        record.first = record.first.other();
    }
    let (mut app, _) = one_move_before_the_end(&record);
    assert_eq!(app.result_trail, ResultTrail::Idle);
    press(&mut app, KeyCode::Enter);
    finish_stroke(&mut app);
    assert_eq!(app.screen, Screen::GameOver);
    let ResultTrail::Ready(trail) = &app.result_trail else {
        panic!("{:?}", app.result_trail)
    };
    assert!(!trail.estimate);
    assert_eq!(trail.perspective, Side::Human);
    assert_eq!(trail.points.len(), record.moves.len());
    assert_eq!(app.trail_request_count(), 1);
    // 終局の画面を何度描いても求め直さない．
    app.on_tick();
    app.on_tick();
    assert_eq!(app.trail_request_count(), 1);
}

#[test]
fn result_band_of_a_large_board_is_estimated_on_a_worker_thread() {
    let record = record::parse(include_str!("../../examples/records/standard-5x5.dnbrec")).unwrap();
    let (mut app, _) = one_move_before_the_end(&record);
    press(&mut app, KeyCode::Enter);
    finish_stroke(&mut app);
    assert_eq!(app.screen, Screen::GameOver);
    assert_eq!(app.result_trail, ResultTrail::Solving);
    let text = super::ui::render_at(&app, 90, 26);
    assert!(text.contains(Msg::Analyzing.text(Lang::En)), "{text}");
    assert!(app.wait_for_result_trail(Duration::from_secs(120)));
    let ResultTrail::Ready(trail) = &app.result_trail else { unreachable!() };
    assert!(trail.estimate);
    assert_eq!(trail.moves, record.moves);
    assert_eq!(app.trail_request_count(), 1);
    let text = super::ui::render_at(&app, 90, 26);
    assert!(text.contains(Msg::Estimate.text(Lang::En)) && !text.contains(Msg::Analyzing.text(Lang::En)));
}

#[test]
fn a_stale_result_band_is_discarded() {
    let record = record::parse(include_str!("../../examples/records/standard-5x5.dnbrec")).unwrap();
    for key in [KeyCode::Char('t'), KeyCode::Enter] {
        let (mut app, _) = one_move_before_the_end(&record);
        press(&mut app, KeyCode::Enter);
        finish_stroke(&mut app);
        assert_eq!(app.result_trail, ResultTrail::Solving);
        // タイトルへ戻る・新しい対局で，求めている途中の帯を捨てる．
        press(&mut app, key);
        assert_eq!(app.result_trail, ResultTrail::Idle);
        // 古い計算が届いても受け取らない．
        assert!(!app.wait_for_result_trail(Duration::from_millis(10)));
        std::thread::sleep(Duration::from_secs(4));
        app.on_tick();
        assert_eq!(app.result_trail, ResultTrail::Idle, "{key:?}");
    }
}

#[test]
fn replay_result_band_is_dropped_when_leaving_the_last_position_and_recomputed_on_return() {
    let record = record::parse(include_str!("../../examples/records/standard-5x5.dnbrec")).unwrap();
    let mut app = App::new_replay(record, Duration::from_millis(1_500), true, false, Lang::En);
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(app.screen, Screen::GameOver);
    assert_eq!(app.result_trail, ResultTrail::Solving);
    assert_eq!(app.trail_request_count(), 1);
    // 最後の局面から 1 手戻ると捨て，届いた古い結果も受け取らない．
    press(&mut app, KeyCode::Left);
    assert_eq!(app.screen, Screen::Playing);
    assert_eq!(app.result_trail, ResultTrail::Idle);
    // 最後の局面に戻ると求め直す．
    press(&mut app, KeyCode::Char('G'));
    assert_eq!(app.trail_request_count(), 2);
    assert!(app.wait_for_result_trail(Duration::from_secs(120)));
    let ResultTrail::Ready(trail) = &app.result_trail else { unreachable!() };
    // リプレイは先手から見る．
    assert_eq!(trail.perspective, app.replay().unwrap().record.first);
    // `t` でタイトルへ戻ると捨てる．
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.result_trail, ResultTrail::Idle);
}
