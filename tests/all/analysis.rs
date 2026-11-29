//! 結果画面の帯（設計書 §4）: 帯の各点が手ごとの評価と一致すること，悪手の規則の境界，閉じる手の前後の符号，
//! 同梱の棋譜の悪手の件数．推定の深さと閾値を選ぶための評価の列の書き出し（`--ignored`）．

use std::time::Instant;

use rs_dots_and_boxes::ai::{self, Difficulty, Rng};
use rs_dots_and_boxes::analysis::{
    AHEAD_MARGIN, BLUNDER_DROP, ESTIMATE_BLUNDER_DROP, ESTIMATE_DEPTH, Evaluator, Standing, TrailPoint, blunder_counts, evaluation_trail,
    evaluation_trail_with, is_blunder, standing,
};
use rs_dots_and_boxes::game::{BoardSize, Game, Side, edge_name};
use rs_dots_and_boxes::record::{self, Record};
use rs_dots_and_boxes::search::{SearchLimits, search};
use rs_dots_and_boxes::solver;

const SAMPLES: [&str; 4] = ["perfect-3x3", "small-2x2", "standard-5x5", "unfinished"];

pub(crate) fn sample(name: &str) -> Record {
    let text = match name {
        "perfect-3x3" => include_str!("../../examples/records/perfect-3x3.dnbrec"),
        "small-2x2" => include_str!("../../examples/records/small-2x2.dnbrec"),
        "standard-5x5" => include_str!("../../examples/records/standard-5x5.dnbrec"),
        "unfinished" => include_str!("../../examples/records/unfinished.dnbrec"),
        _ => unreachable!("{name}"),
    };
    record::parse(text).unwrap()
}

/// 乱数の自己対戦（5×5）: 4 手に 1 手は乱択，残りは Easy．
pub(crate) fn random_game(seed: u64) -> Record {
    let size = BoardSize::new(5, 5).unwrap();
    let mut rng = Rng::from_seed(seed);
    let mut game = Game::new(size, Side::Human);
    while !game.is_over() {
        let legal = game.legal_moves();
        let edge = if rng.chance(25) {
            legal[rng.range(0, legal.len() - 1)]
        } else {
            ai::choose(&game, Difficulty::Easy, None, &mut rng).unwrap()
        };
        game.play(edge).unwrap();
    }
    Record {
        size,
        first: Side::Human,
        names: [None, None],
        moves: game.history.iter().map(|step| step.edge).collect(),
    }
}

#[test]
#[ignore = "prints the evaluation columns used to choose the estimate depth and thresholds"]
fn dump_estimate_columns() {
    let mut games = vec![
        ("standard-5x5".to_string(), sample("standard-5x5")),
        ("unfinished".to_string(), sample("unfinished")),
    ];
    for seed in 1..=4 {
        games.push((format!("random-{seed}"), random_game(seed)));
    }
    // 比べる深さ（`DNB_DEPTHS=2,4,6` のように変えられる）．
    let depths = std::env::var("DNB_DEPTHS")
        .unwrap_or_else(|_| "2,3,4,5".into())
        .split(',')
        .map(|depth| depth.trim().parse::<u8>().unwrap())
        .collect::<Vec<_>>();
    for (name, record) in &games {
        println!("=== {name} ({}x{}) ===", record.size.cols, record.size.rows);
        let mut columns = Vec::new();
        for &depth in &depths {
            let started = Instant::now();
            let points = evaluation_trail_with(&Evaluator::Estimate { depth }, record.size, record.first, &record.moves, record.first);
            let elapsed = started.elapsed();
            println!(
                "depth {depth}: {:.1} ms per position, blunders {:?}",
                elapsed.as_secs_f64() * 1000.0 / (record.moves.len() + 1) as f64,
                points
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.blunder)
                    .map(|(i, p)| (i + 1, p.mover))
                    .collect::<Vec<_>>()
            );
            columns.push(points);
        }
        println!(
            "move side edge     closed | {}",
            depths.iter().map(|d| format!("d{d:<4}")).collect::<Vec<_>>().join(" ")
        );
        let mut game = Game::new(record.size, record.first);
        for (index, &edge) in record.moves.iter().enumerate() {
            let mover = game.to_move;
            game.play(edge).unwrap();
            let values = columns
                .iter()
                .map(|points| {
                    let point = points[index];
                    format!(
                        "{:+3}{}{}",
                        point.value,
                        if point.exact { '=' } else { ' ' },
                        if point.blunder { '!' } else { ' ' }
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            println!(
                "{:>4} {:<5} {:<8} {:>6} | {values}",
                index + 1,
                format!("{mover:?}"),
                edge_name(record.size, edge),
                game.history.last().unwrap().closed
            );
        }
    }
}

/// 局面の値を «手ごとに» 求め直す（帯の実装とは別に書く）: 終局なら実際の得点差，全解析の盤は表，
/// それ以外は深さ固定の探索．手番の側から見た最終の得点差と，理論値か．
fn independent_value(game: &Game) -> (i32, bool) {
    let current = game.score_diff(game.to_move);
    if game.is_over() {
        return (current, true);
    }
    if let Some(table) = solver::table(game.size) {
        return (current + table.value(game.drawn()), true);
    }
    let result = search(game, SearchLimits::depth(ESTIMATE_DEPTH));
    (current + result.best_value().unwrap(), result.exhaustive)
}

/// `side` から見た値に直す．
fn seen_by(game: &Game, value: i32, side: Side) -> i32 {
    if game.to_move == side { value } else { -value }
}

#[test]
fn every_point_of_the_band_matches_a_per_move_evaluation_from_both_sides() {
    for name in SAMPLES {
        let record = sample(name);
        // 手ごとの値（局面の手番から見た値）は視点によらないので 1 回だけ求める．
        let mut game = Game::new(record.size, record.first);
        let mut expected = Vec::new();
        for &edge in &record.moves {
            game.play(edge).unwrap();
            let (value, exact) = independent_value(&game);
            expected.push((game.clone(), value, exact));
        }
        for perspective in [Side::Human, Side::Cpu] {
            let points = evaluation_trail(record.size, record.first, &record.moves, perspective);
            assert_eq!(points.len(), record.moves.len(), "{name}");
            for (index, (point, (game, value, exact))) in points.iter().zip(&expected).enumerate() {
                let seen = seen_by(game, *value, perspective);
                assert_eq!(point.value, seen, "{name} {perspective:?} move {}", index + 1);
                assert_eq!(point.exact, *exact, "{name} {perspective:?} move {}", index + 1);
                assert_eq!(point.edge, record.moves[index]);
                assert_eq!(point.standing, standing(seen, *exact));
            }
            let last = record.game_at(record.moves.len()).unwrap();
            if last.is_over() {
                assert_eq!(
                    points.last().unwrap().value,
                    last.score_diff(perspective),
                    "{name}: the last point is the final score"
                );
                assert!(points.last().unwrap().exact);
            }
            // 悪手の判定は視点によらない．
            let other = evaluation_trail(record.size, record.first, &record.moves, perspective.other());
            assert_eq!(
                points.iter().map(|point| point.blunder).collect::<Vec<_>>(),
                other.iter().map(|point| point.blunder).collect::<Vec<_>>(),
                "{name}"
            );
        }
    }
}

#[test]
fn solved_boards_are_exact_and_larger_boards_are_estimates() {
    assert!(!Evaluator::for_size(BoardSize::new(3, 3).unwrap()).is_estimate());
    assert!(!Evaluator::for_size(BoardSize::new(4, 2).unwrap()).is_estimate());
    assert!(Evaluator::for_size(BoardSize::new(5, 2).unwrap()).is_estimate());
    assert!(Evaluator::for_size(BoardSize::new(5, 5).unwrap()).is_estimate());
    let record = sample("perfect-3x3");
    let points = evaluation_trail(record.size, record.first, &record.moves, record.first);
    assert!(points.iter().all(|point| point.exact));
}

/// 各棋譜の悪手（手の番号は 1 始まり，指した側）．報告と `docs/development.md` に説明がある．
fn blunders_of(points: &[TrailPoint]) -> Vec<(usize, Side)> {
    points
        .iter()
        .enumerate()
        .filter(|(_, point)| point.blunder)
        .map(|(index, point)| (index + 1, point.mover))
        .collect()
}

fn expected_blunders() -> Vec<(&'static str, Vec<(usize, Side)>)> {
    vec![
        ("perfect-3x3", vec![]),
        ("small-2x2", vec![(3, Side::Human), (4, Side::Cpu), (5, Side::Human)]),
        ("standard-5x5", vec![(29, Side::Human), (30, Side::Cpu)]),
        ("unfinished", vec![(13, Side::Cpu), (14, Side::Human)]),
    ]
}

#[test]
fn sample_records_have_their_documented_blunders() {
    for (name, blunders) in expected_blunders() {
        let record = sample(name);
        let points = evaluation_trail(record.size, record.first, &record.moves, record.first);
        assert_eq!(blunders_of(&points), blunders, "{name}");
        let counts = blunder_counts(&points);
        assert_eq!(counts.human + counts.cpu, blunders.len(), "{name}");
        assert_eq!(counts.of(Side::Human), blunders.iter().filter(|(_, side)| *side == Side::Human).count());
    }
}

#[test]
fn perfect_play_has_no_blunder() {
    let record = sample("perfect-3x3");
    for perspective in [Side::Human, Side::Cpu] {
        let points = evaluation_trail(record.size, record.first, &record.moves, perspective);
        assert_eq!(blunder_counts(&points), Default::default());
        // 双方最善なので値は最初から最後まで同じ（後手の 3 箱差の勝ち）．
        let second = record.first.other();
        let expected = if perspective == second { 3 } else { -3 };
        assert!(points.iter().all(|point| point.value == expected), "{perspective:?}");
    }
}

#[test]
fn blunder_rule_boundaries_on_exact_values() {
    // 区分の悪化は差 2 でも悪手．
    assert!(is_blunder(1, -1, true), "win to loss");
    assert!(is_blunder(2, 0, true), "win to draw");
    assert!(is_blunder(0, -2, true), "draw to loss");
    // 区分が同じなら差 2 は悪手でない，差 4 は悪手．
    assert!(!is_blunder(6, 4, true));
    assert!(is_blunder(6, 2, true));
    assert_eq!(BLUNDER_DROP, 4);
    assert!(is_blunder(BLUNDER_DROP + 1, 1, true));
    assert!(!is_blunder(BLUNDER_DROP + 1, 3, true));
    // 既に負けの局面からの手: 区分は悪くなりようがないので，差 2 までは悪手でない（差 4 以上の大損は悪手）．
    assert!(!is_blunder(-1, -3, true));
    assert!(!is_blunder(-2, -4, true));
    assert!(is_blunder(-1, -5, true));
    // 最善手・値が上がる手は悪手でない．
    assert!(!is_blunder(3, 3, true));
    assert!(!is_blunder(-3, 1, true));
}

#[test]
fn blunder_rule_boundaries_on_estimates() {
    assert_eq!((ESTIMATE_DEPTH, AHEAD_MARGIN, ESTIMATE_BLUNDER_DROP), (4, 4, 4));
    // 優勢から劣勢への転落は悪手．
    assert!(is_blunder(AHEAD_MARGIN, -AHEAD_MARGIN, false));
    // 互角の中の «手番の側が 3 箱ほど不利に見える» 揺れ（±3）は，指した側にとっては値が上がる向きなので悪手にならない．
    assert!(!is_blunder(-3, 3, false));
    // 互角の中で 2〜3 下がる手は悪手でない．
    assert!(!is_blunder(3, 0, false));
    assert!(!is_blunder(1, -2, false));
    // 閾値ちょうどの下落は悪手，1 少なければ悪手でない（同じ段階の中で）．
    let top = 3 * ESTIMATE_BLUNDER_DROP + 3 * AHEAD_MARGIN;
    assert!(is_blunder(top, top - ESTIMATE_BLUNDER_DROP, false));
    assert!(!is_blunder(top, top - ESTIMATE_BLUNDER_DROP + 1, false));
    // 段階の境目．
    assert_eq!(standing(AHEAD_MARGIN, false), Standing::Ahead);
    assert_eq!(standing(AHEAD_MARGIN - 1, false), Standing::Even);
    assert_eq!(standing(-AHEAD_MARGIN, false), Standing::Behind);
    assert_eq!(standing(1, true), Standing::Ahead);
    assert_eq!(standing(0, true), Standing::Even);
    assert_eq!(standing(-1, true), Standing::Behind);
}

#[test]
fn closing_moves_keep_the_side_and_the_sign() {
    for name in ["perfect-3x3", "small-2x2"] {
        let record = sample(name);
        let table = solver::table(record.size).unwrap();
        let points = evaluation_trail(record.size, record.first, &record.moves, Side::Human);
        let mut game = Game::new(record.size, record.first);
        let mut checked = 0;
        for (index, &edge) in record.moves.iter().enumerate() {
            let mover = game.to_move;
            let closed = game.play(edge).unwrap();
            let point = points[index];
            assert_eq!(point.closed, closed);
            assert_eq!(point.mover, mover);
            if closed > 0 && !game.is_over() {
                // 閉じたので同じ側が続ける: 手番の側の値（表）を符号を変えずに足す．
                assert_eq!(game.to_move, mover, "{name} move {}", index + 1);
                let mover_view = game.score_diff(mover) + table.value(game.drawn());
                let expected = if mover == Side::Human { mover_view } else { -mover_view };
                assert_eq!(point.value, expected, "{name} move {}", index + 1);
                // 次の点は同じ側が指した手．
                assert_eq!(points[index + 1].mover, mover);
                checked += 1;
            }
        }
        assert!(checked > 0, "{name} has no closing move followed by the same side");
    }
}

#[test]
#[ignore = "prints the band of every sample record"]
fn dump_sample_trails() {
    for name in SAMPLES {
        let record = sample(name);
        let points = evaluation_trail(record.size, record.first, &record.moves, record.first);
        println!("=== {name} (seen by the first player, {:?}) ===", record.first);
        for (index, point) in points.iter().enumerate() {
            println!(
                "{:>3} {:<5} {:<6} +{} {:+3}{} {:?}{}",
                index + 1,
                format!("{:?}", point.mover),
                edge_name(record.size, point.edge),
                point.closed,
                point.value,
                if point.exact { '=' } else { '?' },
                point.standing,
                if point.blunder { "  BLUNDER" } else { "" }
            );
        }
    }
}

/// 推定の帯の速さ（5×5．release で 1 局面 50 ms 以内が目標．参考値として出力する）．
#[test]
#[ignore = "timing; run with --release"]
fn estimate_band_time() {
    let mut games = vec![sample("standard-5x5")];
    games.extend((1..=4).map(random_game));
    let mut worst = 0.0_f64;
    let mut total = 0.0_f64;
    let mut positions = 0;
    for record in &games {
        let mut game = Game::new(record.size, record.first);
        for &edge in &record.moves {
            game.play(edge).unwrap();
            let started = Instant::now();
            let _ = Evaluator::Estimate { depth: ESTIMATE_DEPTH }.position_value(&game);
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            total += ms;
            positions += 1;
        }
        let started = Instant::now();
        let _ = evaluation_trail(record.size, record.first, &record.moves, record.first);
        println!("band of {} moves: {:.0} ms", record.moves.len(), started.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "depth {ESTIMATE_DEPTH}: {positions} positions, mean {:.1} ms, worst {worst:.1} ms",
        total / positions as f64
    );
}
