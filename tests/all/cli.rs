//! コマンドライン: `replay --print`，誤りの出し方，盤の大きさの範囲，`--record-dir` の併用の誤り．

use std::io::Write;
use std::process::{Command, Stdio};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_rs-dots-and-boxes")
}

fn run_with_stdin(args: &[&str], input: &str) -> std::process::Output {
    let mut child = Command::new(binary())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn help_lists_normal_and_replay_options() {
    let output = Command::new(binary()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for expected in ["--cols", "--rows", "--record-dir", "--lang", "--graphics", "replay", "graphics"] {
        assert!(stdout.contains(expected), "{stdout}");
    }
    assert!(stdout.contains("[possible values: auto, kitty, sixel, iterm2, off]"), "{stdout}");
}

#[test]
fn replay_help_only_lists_replay_and_shared_options() {
    let output = Command::new(binary()).args(["replay", "--help"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for expected in ["--interval", "--paused", "--exit-on-end", "--print", "--lang", "--graphics"] {
        assert!(stdout.contains(expected), "{stdout}");
    }
    for normal_only in ["--cols", "--rows", "--record-dir"] {
        assert!(!stdout.contains(normal_only), "{normal_only} leaked into replay help:\n{stdout}");
    }
}

#[test]
fn replay_rejects_normal_game_only_options_even_before_the_subcommand() {
    for normal_only in [["--cols", "4"], ["--rows", "4"], ["--record-dir", "."]] {
        let output = Command::new(binary())
            .args(normal_only)
            .args(["replay", "examples/records/unfinished.dnbrec", "--print"])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{normal_only:?} was silently accepted");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("cannot be used with replay"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn replay_print_contains_every_move_the_board_and_the_result() {
    let output = Command::new(binary())
        .args(["replay", "examples/records/perfect-3x3.dnbrec", "--print"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Move 1: Alice a1-b1\n+---+   +   +\n\n+   +   +   +\n"), "{stdout}");
    assert!(stdout.contains("Move 24: "), "{stdout}");
    assert!(stdout.contains("(+"), "{stdout}");
    assert!(stdout.contains("| C |"), "{stdout}");
    assert!(stdout.contains("| H |"), "{stdout}");
    assert!(stdout.ends_with("Score: Alice 3 – Bob 6\nWinner: Bob\n"), "{stdout}");
}

#[test]
fn replay_print_uses_requested_japanese_language() {
    let output = Command::new(binary())
        .args(["replay", "examples/records/perfect-3x3.dnbrec", "--lang", "ja", "--print"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("手数 1: Alice a1-b1"), "{stdout}");
    assert!(stdout.ends_with("得点: Alice 3 – Bob 6\n勝者: Bob\n"), "{stdout}");
}

#[test]
fn replay_print_distinguishes_draw_and_unfinished() {
    let output = Command::new(binary())
        .args(["replay", "examples/records/small-2x2.dnbrec", "--print"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().ends_with("Result: draw\n"));

    let output = run_with_stdin(&["replay", "-", "--print"], "a1-b1\nb2-c2\n");
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().ends_with("End of record (unfinished)\n"));
}

#[test]
fn replay_reads_stdin_and_invalid_input_uses_prefix_and_exit_one() {
    let output = run_with_stdin(&["replay", "-", "--print"], "cols = 6\n");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("rs-dots-and-boxes: "), "{stderr}");
    assert!(stderr.contains("line 1"), "{stderr}");

    let output = run_with_stdin(&["replay", "-", "--print"], "a1-b1\na1-b1\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr).unwrap().contains("line 2: edge a1-b1 is already drawn"));
}

#[test]
fn invalid_normal_board_size_exits_before_starting_the_tui() {
    for arguments in [["--cols", "1"], ["--rows", "6"]] {
        let output = Command::new(binary()).args(arguments).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with("rs-dots-and-boxes: board size must be"), "{stderr}");
    }
}
