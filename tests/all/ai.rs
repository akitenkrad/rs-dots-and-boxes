//! CPU: Easy は閉じられる箱を必ず取り，安全な辺があれば渡さない．Strong は表の最善手だけを選ぶ．

use rs_dots_and_boxes::ai::{self, Difficulty, Rng, capturing_edges, handout_size, safe_edges};
use rs_dots_and_boxes::game::{BoardSize, Game, Outcome, Side, parse_edge};
use rs_dots_and_boxes::solver;

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn random_game(board: BoardSize, seed: u64, moves: usize) -> Game {
    let mut rng = Rng::from_seed(seed);
    let mut game = Game::new(board, Side::Human);
    for _ in 0..moves {
        if game.is_over() {
            break;
        }
        let legal = game.legal_moves();
        game.play(legal[rng.range(0, legal.len() - 1)]).unwrap();
    }
    game
}

#[test]
fn easy_always_takes_a_box_it_can_close_and_otherwise_gives_nothing_away() {
    for seed in 1..200 {
        let board = if seed % 2 == 0 { size(3, 3) } else { size(4, 4) };
        let game = random_game(board, seed, (seed as usize * 7) % board.edges());
        if game.is_over() {
            continue;
        }
        let edge = ai::choose(&game, Difficulty::Easy, None, &mut Rng::from_seed(seed)).unwrap();
        let captures = capturing_edges(&game);
        let safe = safe_edges(&game);
        if !captures.is_empty() {
            assert!(captures.contains(&edge), "seed {seed}");
        } else if !safe.is_empty() {
            assert!(safe.contains(&edge), "seed {seed}");
        } else {
            // 渡す箱が最も少ない辺．
            let given = handout_size(&game.geometry, game.drawn(), edge);
            let fewest = game
                .legal_moves()
                .into_iter()
                .map(|candidate| handout_size(&game.geometry, game.drawn(), candidate))
                .min()
                .unwrap();
            assert_eq!(given, fewest, "seed {seed}");
        }
    }
}

#[test]
fn handout_counts_the_boxes_the_opponent_can_take() {
    // 3×3 の上の段が 3 箱の鎖のとき，その中の辺を引くと 3 箱を渡す．
    let board = size(3, 3);
    let mut game = Game::new(board, Side::Human);
    for name in ["a1-b1", "b1-c1", "c1-d1", "a2-b2", "b2-c2", "c2-d2"] {
        game.play(parse_edge(name, board).unwrap()).unwrap();
    }
    assert_eq!(handout_size(&game.geometry, game.drawn(), parse_edge("a1-a2", board).unwrap()), 3);
    assert_eq!(handout_size(&game.geometry, game.drawn(), parse_edge("b1-b2", board).unwrap()), 3);
}

#[test]
fn strong_picks_only_best_edges_on_solved_boards() {
    for board in [size(2, 2), size(3, 2), size(3, 3)] {
        let table = solver::table(board).unwrap();
        for seed in 1..40 {
            let game = random_game(board, seed, seed as usize % board.edges());
            if game.is_over() {
                continue;
            }
            let edge = ai::choose(&game, Difficulty::Strong, Some(&table), &mut Rng::from_seed(seed)).unwrap();
            assert_eq!(table.move_value(game.drawn(), edge), table.value(game.drawn()), "{board:?} seed {seed}");
        }
    }
}

#[test]
fn strong_never_loses_the_won_side_of_a_solved_board() {
    // 3×3 は後手の勝ち．Strong が後手なら Easy にも Normal にも負けない．
    let board = size(3, 3);
    let table = solver::table(board).unwrap();
    for (difficulty, seed) in [
        (Difficulty::Easy, 1),
        (Difficulty::Easy, 2),
        (Difficulty::Normal, 3),
        (Difficulty::Normal, 4),
    ] {
        let mut rng = Rng::from_seed(seed);
        let mut game = Game::new(board, Side::Human);
        while !game.is_over() {
            let level = if game.to_move == Side::Human { difficulty } else { Difficulty::Strong };
            let edge = ai::choose(&game, level, Some(&table), &mut rng).unwrap();
            game.play(edge).unwrap();
        }
        assert_eq!(game.outcome(), Some(Outcome::Win(Side::Cpu)), "{difficulty:?} {seed}");
        assert!(game.score(Side::Cpu) >= 6, "{difficulty:?} {seed}");
    }
}

#[test]
fn every_level_plays_only_legal_edges_on_large_boards() {
    let board = size(4, 4);
    let game = random_game(board, 77, 20);
    for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Strong] {
        let started = std::time::Instant::now();
        let edge = ai::choose(&game, difficulty, None, &mut Rng::from_seed(1)).unwrap();
        assert!(!game.is_drawn(edge));
        // 時間制限つきの探索は緩い上限内に返る．
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{difficulty:?} {:?}",
            started.elapsed()
        );
    }
}

/// 大きい盤での Strong 対 Easy・Normal の自己対戦（各 10 局．先後を入れ替える）．
#[test]
#[ignore = "self-play on 4x4 and 5x5; release only, about 7 minutes"]
fn strong_self_play_on_large_boards() {
    // 探索は時間で深さが決まるので，最適化なしでは弱くなり結果の意味が変わる．release でだけ指す．
    if cfg!(debug_assertions) {
        println!("strong_self_play_on_large_boards: run with --release");
        return;
    }
    for board in [size(4, 4), size(5, 5)] {
        for opponent in [Difficulty::Easy, Difficulty::Normal] {
            let (mut wins, mut draws, mut losses, mut margin) = (0, 0, 0, 0_i32);
            for game_index in 0..10_u64 {
                let strong_side = if game_index % 2 == 0 { Side::Human } else { Side::Cpu };
                let mut rng = Rng::from_seed(100 + game_index);
                let mut game = Game::new(board, Side::Human);
                while !game.is_over() {
                    let level = if game.to_move == strong_side { Difficulty::Strong } else { opponent };
                    let edge = ai::choose(&game, level, None, &mut rng).unwrap();
                    game.play(edge).unwrap();
                }
                margin += game.score_diff(strong_side);
                match game.outcome() {
                    Some(Outcome::Win(side)) if side == strong_side => wins += 1,
                    Some(Outcome::Draw) => draws += 1,
                    _ => losses += 1,
                }
            }
            println!(
                "{}x{} Strong vs {opponent:?}: {wins} wins, {draws} draws, {losses} losses, average margin {:+.1}",
                board.cols,
                board.rows,
                f64::from(margin) / 10.0
            );
        }
    }
}
