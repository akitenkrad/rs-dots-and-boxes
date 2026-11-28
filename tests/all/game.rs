//! 規則: 辺の番号と点の表記，閉じたらもう 1 手，2 箱同時，終局，引き分け．

use rs_dots_and_boxes::game::{BoardSize, Edge, Game, MoveError, Outcome, Side, edge_name, parse_edge};

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

fn play(game: &mut Game, name: &str) -> u8 {
    let edge = parse_edge(name, game.size).unwrap_or_else(|| panic!("{name}"));
    game.play(edge).unwrap()
}

#[test]
fn board_sizes_count_dots_edges_and_boxes() {
    let board = size(3, 3);
    assert_eq!((board.dots(), board.edges(), board.boxes()), (16, 24, 9));
    let board = size(5, 5);
    assert_eq!((board.dots(), board.edges(), board.boxes()), (36, 60, 25));
    assert_eq!(board.full_mask().count_ones(), 60);
    assert_eq!(size(2, 2).edges(), 12);
    assert_eq!(size(3, 2).edges(), 17);
    assert_eq!(size(4, 2).edges(), 22);
    assert!(BoardSize::new(1, 3).is_err());
    assert!(BoardSize::new(3, 6).is_err());
    let error = BoardSize::new(6, 2).unwrap_err().to_string();
    assert!(error.contains("2..=5"), "{error}");
    assert_eq!(BoardSize::default(), size(3, 3));
}

#[test]
fn edge_names_round_trip_on_every_board() {
    for cols in 2..=5 {
        for rows in 2..=5 {
            let board = size(cols, rows);
            for edge in 0..board.edges() {
                let name = edge_name(board, edge);
                assert_eq!(parse_edge(&name, board), Some(edge), "{name}");
                // 逆順も受ける．
                let (left, right) = name.split_once('-').unwrap();
                assert_eq!(parse_edge(&format!("{right}-{left}"), board), Some(edge), "{name}");
            }
        }
    }
    let board = size(3, 3);
    assert_eq!(edge_name(board, 0), "a1-b1");
    assert_eq!(board.edge(0), Edge::Horizontal { row: 0, col: 0 });
    assert_eq!(edge_name(board, board.horizontal_edges()), "a1-a2");
    assert_eq!(edge_name(board, board.edges() - 1), "d3-d4");
    for bad in ["a1-c1", "a1-b2", "a1-a1", "a1", "e1-e2", "a5-b5", "a0-b0", "1a-1b", "a1-b1-c1", ""] {
        assert_eq!(parse_edge(bad, board), None, "{bad}");
    }
    assert_eq!(parse_edge("A1-B1", board), Some(0));
}

#[test]
fn closing_a_box_keeps_the_turn_and_other_moves_pass_it() {
    let mut game = Game::new(size(2, 2), Side::Human);
    assert_eq!(play(&mut game, "a1-b1"), 0);
    assert_eq!(game.to_move, Side::Cpu);
    assert_eq!(play(&mut game, "a1-a2"), 0);
    assert_eq!(game.to_move, Side::Human);
    assert_eq!(play(&mut game, "b1-b2"), 0);
    assert_eq!(game.to_move, Side::Cpu);
    // CPU が 4 辺目を引いて箱を取り，もう 1 手引く．
    assert_eq!(play(&mut game, "a2-b2"), 1);
    assert_eq!(game.to_move, Side::Cpu);
    assert_eq!(game.owner(0), Some(Side::Cpu));
    assert_eq!(game.score(Side::Cpu), 1);
    assert_eq!(game.score_diff(Side::Human), -1);
    assert_eq!(game.remaining_boxes(), 3);
    assert_eq!(play(&mut game, "c1-c2"), 0);
    assert_eq!(game.to_move, Side::Human);
    assert_eq!(
        game.last_turn_edges(),
        vec![parse_edge("a2-b2", game.size).unwrap(), parse_edge("c1-c2", game.size).unwrap()]
    );
}

#[test]
fn one_edge_can_close_two_boxes() {
    let mut game = Game::new(size(2, 2), Side::Human);
    for name in ["a1-b1", "b1-c1", "a1-a2", "c1-c2", "a2-b2", "b2-c2"] {
        assert_eq!(play(&mut game, name), 0);
    }
    // 真ん中の縦の辺で上の 2 箱が同時に閉じる．
    let mover = game.to_move;
    assert_eq!(play(&mut game, "b1-b2"), 2);
    assert_eq!(game.score(mover), 2);
    assert_eq!(game.to_move, mover);
}

#[test]
fn drawn_edges_and_finished_games_reject_moves() {
    let board = size(2, 2);
    let mut game = Game::new(board, Side::Human);
    play(&mut game, "a1-b1");
    assert_eq!(game.play(0), Err(MoveError::AlreadyDrawn));
    assert_eq!(game.play(board.edges()), Err(MoveError::OutOfRange));
    for edge in 0..board.edges() {
        if !game.is_drawn(edge) {
            game.play(edge).unwrap();
        }
    }
    assert!(game.is_over());
    assert_eq!(game.play(0), Err(MoveError::GameOver));
    assert!(game.legal_moves().is_empty());
}

#[test]
fn the_game_ends_when_every_edge_is_drawn_and_most_boxes_wins() {
    // 3×3 は箱が奇数なので必ず勝敗がつく．
    let board = size(3, 3);
    let mut game = Game::new(board, Side::Human);
    for edge in 0..board.edges() {
        assert_eq!(game.outcome(), None);
        game.play(edge).unwrap();
    }
    assert_eq!(game.score(Side::Human) + game.score(Side::Cpu), 9);
    assert!(matches!(game.outcome(), Some(Outcome::Win(_))));
}

#[test]
fn even_boards_can_end_in_a_draw() {
    // 2×2: 上の 2 箱を CPU，下の 2 箱をあなたが取る．
    let mut game = Game::new(size(2, 2), Side::Human);
    for name in ["a1-b1", "b1-c1", "a1-a2", "c1-c2", "a2-b2", "b2-c2"] {
        play(&mut game, name);
    }
    assert_eq!(game.to_move, Side::Human);
    play(&mut game, "a3-b3"); // あなた（閉じない）
    play(&mut game, "b1-b2"); // CPU が上の 2 箱
    play(&mut game, "b3-c3"); // CPU（閉じない）
    play(&mut game, "a2-a3"); // あなた（閉じない）
    play(&mut game, "c2-c3"); // CPU（閉じない）
    assert_eq!(game.to_move, Side::Human);
    play(&mut game, "b2-b3"); // あなたが下の 2 箱
    assert!(game.is_over());
    assert_eq!((game.score(Side::Human), game.score(Side::Cpu)), (2, 2));
    assert_eq!(game.outcome(), Some(Outcome::Draw));
}
