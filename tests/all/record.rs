//! `.dnbrec` 棋譜: 往復，誤りの行番号，逆順の表記，同梱の棋譜．

use rs_dots_and_boxes::ai::{self, Difficulty, Rng};
use rs_dots_and_boxes::game::{BoardSize, Game, Outcome, Side, edge_name, parse_edge};
use rs_dots_and_boxes::record::{self, Record, RecordError};
use rs_dots_and_boxes::search::{SearchLimits, best_moves, search};
use rs_dots_and_boxes::solver;

fn size(cols: usize, rows: usize) -> BoardSize {
    BoardSize::new(cols, rows).unwrap()
}

const SAMPLES: [(&str, &str); 4] = [
    ("perfect-3x3", include_str!("../../examples/records/perfect-3x3.dnbrec")),
    ("small-2x2", include_str!("../../examples/records/small-2x2.dnbrec")),
    ("standard-5x5", include_str!("../../examples/records/standard-5x5.dnbrec")),
    ("unfinished", include_str!("../../examples/records/unfinished.dnbrec")),
];

#[test]
fn round_trip_keeps_size_first_names_and_moves() {
    let board = size(4, 3);
    let mut game = Game::new(board, Side::Cpu);
    let mut rng = Rng::from_seed(3);
    for _ in 0..12 {
        let edge = ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap();
        game.play(edge).unwrap();
    }
    let original = Record {
        size: board,
        first: Side::Cpu,
        names: [Some("Alice".into()), Some("Bob".into())],
        moves: game.history.iter().map(|step| step.edge).collect(),
    };
    let text = original.to_text();
    assert!(text.starts_with("# rs-dots-and-boxes record v1\ncols  = 4\nrows  = 3\nfirst = cpu\nhuman = Alice\ncpu   = Bob\n\n"));
    assert_eq!(record::parse(&text).unwrap(), original);
    assert_eq!(original.game_at(original.moves.len()).unwrap(), game);
    assert!(original.game_at(original.moves.len() + 1).is_none());
}

#[test]
fn moves_accept_reversed_dots_comments_and_blank_lines() {
    let text = "# comment\ncols = 2\nrows = 2\n\nb1-a1   # reversed\n\na1-a2\n  a2-b2  \n";
    let parsed = record::parse(text).unwrap();
    let board = size(2, 2);
    assert_eq!(
        parsed.moves,
        vec![
            parse_edge("a1-b1", board).unwrap(),
            parse_edge("a1-a2", board).unwrap(),
            parse_edge("a2-b2", board).unwrap()
        ]
    );
    assert_eq!(parsed.first, Side::Human);
    assert_eq!(parsed.names, [None, None]);
    // 書き出しは常に左・上の点が先．
    assert!(parsed.to_text().contains("\na1-b1\n"));
}

/// 誤りの種類を確かめる関数．
type ErrorCheck = fn(&RecordError) -> bool;

#[test]
fn errors_carry_their_line_numbers() {
    let cases: [(&str, ErrorCheck, usize); 10] = [
        ("cols = 3\ncolour = red\n", |error| matches!(error, RecordError::UnknownKey { .. }), 2),
        ("cols = 3\ncols = 4\n", |error| matches!(error, RecordError::DuplicateKey { .. }), 2),
        ("a1-b1\ncols = 3\n", |error| matches!(error, RecordError::HeaderAfterMove { .. }), 2),
        ("first = alice\n", |error| matches!(error, RecordError::InvalidFirst { .. }), 1),
        ("rows = 6\n", |error| matches!(error, RecordError::InvalidSize { .. }), 1),
        ("cols = x\n", |error| matches!(error, RecordError::InvalidSize { .. }), 1),
        ("human =\n", |error| matches!(error, RecordError::EmptyName { .. }), 1),
        ("a1-c1\n", |error| matches!(error, RecordError::InvalidMove { .. }), 1),
        ("a1-b1\n\nb1-a1\n", |error| matches!(error, RecordError::EdgeAlreadyDrawn { .. }), 3),
        ("z9-z10\n", |error| matches!(error, RecordError::InvalidMove { .. }), 1),
    ];
    for (text, check, line) in cases {
        let error = record::parse(text).unwrap_err();
        assert!(check(&error), "{text:?}: {error:?}");
        assert_eq!(error.line(), line, "{text:?}");
        assert!(error.to_string().starts_with(&format!("line {line}: ")), "{error}");
    }
    let error = record::parse("rows = 6\n").unwrap_err();
    assert!(error.to_string().contains("2..=5"), "{error}");

    // 終局後の手．
    let board = size(2, 2);
    let mut text = String::from("cols = 2\nrows = 2\n");
    for edge in 0..board.edges() {
        text.push_str(&edge_name(board, edge));
        text.push('\n');
    }
    text.push_str("a1-b1\n");
    let error = record::parse(&text).unwrap_err();
    assert_eq!(error, RecordError::MoveAfterGameOver { line: 15 });
}

#[test]
fn every_sample_record_parses_and_round_trips() {
    for (name, text) in SAMPLES {
        let parsed = record::parse(text).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(record::parse(&parsed.to_text()).unwrap(), parsed, "{name}");
        assert!(parsed.game_at(parsed.moves.len()).is_some(), "{name}");
    }
}

#[test]
fn perfect_three_by_three_is_best_play_and_a_six_three_win_for_the_second_player() {
    let parsed = record::parse(SAMPLES[0].1).unwrap();
    assert_eq!(parsed.size, size(3, 3));
    let table = solver::table(parsed.size).unwrap();
    let mut game = Game::new(parsed.size, parsed.first);
    for &edge in &parsed.moves {
        // どの手も表の最善手（悪手 0 件）．
        assert_eq!(
            table.move_value(game.drawn(), edge),
            table.value(game.drawn()),
            "{}",
            edge_name(parsed.size, edge)
        );
        game.play(edge).unwrap();
    }
    assert!(game.is_over());
    assert_eq!(game.outcome(), Some(Outcome::Win(parsed.first.other())));
    assert_eq!((game.score(parsed.first), game.score(parsed.first.other())), (3, 6));
}

#[test]
fn other_samples_have_the_documented_shape() {
    let small = record::parse(SAMPLES[1].1).unwrap();
    let game = small.game_at(small.moves.len()).unwrap();
    assert_eq!(small.size, size(2, 2));
    assert_eq!(game.outcome(), Some(Outcome::Draw));

    let standard = record::parse(SAMPLES[2].1).unwrap();
    assert_eq!(standard.size, size(5, 5));
    assert!(standard.game_at(standard.moves.len()).unwrap().is_over());

    let unfinished = record::parse(SAMPLES[3].1).unwrap();
    assert!(!unfinished.game_at(unfinished.moves.len()).unwrap().is_over());
}

/// 同梱の棋譜を作り直す（決定的: 表の最善手は番号の小さい辺，探索は深さ固定，乱数は種を固定）．
/// `RS_DOTS_AND_BOXES_WRITE=1` のときだけ書き直し，それ以外は作り直した棋譜が同梱のものと同じことを確かめる．
#[test]
#[ignore = "regenerates examples/records/*.dnbrec (writes them with RS_DOTS_AND_BOXES_WRITE=1)"]
fn write_sample_records() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/records");
    let names = [Some("Alice".to_string()), Some("Bob".to_string())];

    // 3×3: 双方が表の最善手（同点は番号の小さい辺）．
    let board = size(3, 3);
    let table = solver::table(board).unwrap();
    let mut game = Game::new(board, Side::Human);
    while !game.is_over() {
        let edge = table.best_moves(game.drawn())[0];
        game.play(edge).unwrap();
    }
    write(
        &root,
        "perfect-3x3",
        "Both sides play a best edge (lowest-numbered on ties): the second player wins 6-3.",
        &game,
        &names,
    );

    // 2×2: 引き分けに終わる対局（Easy どうし，種を探す）．
    let board = size(2, 2);
    let game = (1..)
        .map(|seed| {
            let mut rng = Rng::from_seed(seed);
            let mut game = Game::new(board, Side::Human);
            while !game.is_over() {
                let edge = ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap();
                game.play(edge).unwrap();
            }
            game
        })
        .find(|game| game.outcome() == Some(Outcome::Draw))
        .unwrap();
    write(
        &root,
        "small-2x2",
        "A 2x2 board has an even number of boxes, so a game can end in a draw.",
        &game,
        &names,
    );

    // 5×5: 先手は深さ 3 の探索，後手は Easy（種 2026）．
    let board = size(5, 5);
    let mut game = Game::new(board, Side::Human);
    let mut rng = Rng::from_seed(2026);
    while !game.is_over() {
        let edge = if game.to_move == Side::Human {
            best_moves(&search(&game, SearchLimits::depth(3)))[0]
        } else {
            ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap()
        };
        game.play(edge).unwrap();
    }
    write(
        &root,
        "standard-5x5",
        "A 5x5 game: the first player searches 3 moves deep, the second plays like a beginner.",
        &game,
        &names,
    );

    // 途中で終わる棋譜（4×3 の 14 手）．
    let board = size(4, 3);
    let mut game = Game::new(board, Side::Cpu);
    let mut rng = Rng::from_seed(9);
    for _ in 0..14 {
        let edge = ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap();
        game.play(edge).unwrap();
    }
    write(
        &root,
        "unfinished",
        "An unfinished 4x3 game: replay stops with \"End of record\".",
        &game,
        &[None, None],
    );
}

fn write(root: &std::path::Path, name: &str, comment: &str, game: &Game, names: &[Option<String>; 2]) {
    let record = Record {
        size: game.size,
        first: game.first,
        names: names.clone(),
        moves: game.history.iter().map(|step| step.edge).collect(),
    };
    let text = record.to_text().replacen('\n', &format!("\n# {comment}\n"), 1);
    let path = root.join(format!("{name}.dnbrec"));
    if std::env::var_os("RS_DOTS_AND_BOXES_WRITE").is_none() {
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            text,
            "{} differs from the generator",
            path.display()
        );
        return;
    }
    std::fs::write(&path, text).unwrap();
    println!(
        "wrote {} ({} moves, {}-{})",
        path.display(),
        record.moves.len(),
        game.score(Side::Human),
        game.score(Side::Cpu)
    );
}
