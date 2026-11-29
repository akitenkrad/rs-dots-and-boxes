**English** | [日本語](development.ja.md)

# Development

## Building

```sh
cargo build --release
cargo run --release                      # play
cargo run --release -- replay FILE       # replay a record
```

rs-dots-and-boxes uses Rust edition 2024, [ratatui](https://ratatui.rs) for drawing and [clap](https://docs.rs/clap) for the command line. Terminal image detection, terminal set-up and teardown, the image cache, the stroke font of the title logo and the version string come from [term-graphics](https://github.com/akitenkrad/rs-term-graphics), pinned to a commit. Its structure follows [rs-connect-four](https://github.com/akitenkrad/rs-connect-four) and [rs-nim](https://github.com/akitenkrad/rs-nim).

## Source layout

| File | Role |
|---|---|
| `build.rs` | Embeds the short git commit hash as `RS_DOTS_AND_BOXES_GIT_HASH` (`unknown` when git is not available) |
| `src/main.rs` | Command-line parsing (including `--graphics`), the event loop (33 ms tick), terminal set-up and teardown, image detection, the `graphics` subcommand and `replay --print` |
| `src/lib.rs` | Exposes the modules below as a library for the integration tests |
| `src/game.rs` | Board sizes from 2 × 2 to 5 × 5 boxes, edge numbering (horizontal edges row by row, then vertical edges), the drawn edges as a `u64`, the rules (closing a box keeps the turn), the score and the dot names (`a1-b1`). Independent of the UI |
| `src/solver.rs` | The complete solve of boards with up to 24 edges: one `i8` per set of drawn edges, filled from the full board down to the empty one; cached per board size for the session |
| `src/search.rs` | Negamax with alpha-beta pruning, a two-bound transposition table, iterative deepening, the capture rule, exact chains-and-loops endgames and the leaf estimate |
| `src/chains.rs` | Chains, loops and capturable boxes, the long chain rule parity, and the value of endgames with only chains and loops |
| `src/ai.rs` | Difficulty levels, CPU move selection and a small xorshift RNG |
| `src/record.rs` | Reading and writing `.dnbrec` records, and rebuilding the position after any number of edges |
| `src/i18n.rs` | English and Japanese text for everything the user sees |
| `src/app.rs` | Screens (title, About, game), input and the edge cursor, normal and replay modes (including `t` from a replay to the title), the solve and the CPU and analysis searches on background threads, the stroke animation, session tally, confetti and rain |
| `src/ui/mod.rs` | Drawing (including the About screen and the version on the title screen), and the terminal size needed for a given board. Uses the images below when the terminal can show them, and text otherwise |
| `src/ui/board_image.rs` | The dots, edges and boxes as one image: the background, the faint dotted marks of the edges and the dots (drawn once per board size and cell size), drawn edges (the last one yellow and thicker, the rest of that turn pale yellow), boxes in the colour of their owner, the cursor frame, hint lines, the evaluation dashes and values, and the growing edge and filling box. Cached by board state, size, cursor, the last turn, hints, shown evaluation colours and values, quantised animation progress and cell size |
| `src/ui/title_image.rs` | The “DOTS AND BOXES” title logo as one image in the stroke font of term-graphics, between a blue and a red box, cached by cell size and size in cells |
| `src/build_info.rs` | The version string `v0.1.0 (abc1234)` shown on the title and About screens |
| `src/graphics.rs` | Re-exports the terminal image detection of term-graphics; the reasons are worded in `i18n.rs` |

The solve, the CPU and the evaluation panel run on background threads. Each CPU or analysis request carries the current game's ID, so a result that arrives after you start a new game, move in a replay or go back to the title is discarded. While the table of a solved board is being built, Normal and Strong wait for it and the evaluation panel and hints show "Analyzing…"; Easy does not use the table and does not wait.

### Values and their sign

Every value — in the table, in the search and in `EdgeEvaluation` — is a score difference from the point of view of the player to move. The table and the search hold the difference of the **boxes still to be won** (the boxes already taken are not included), which depends only on the set of drawn edges. An edge that closes a box adds its boxes and keeps the sign, because the same player moves again; any other edge negates. The evaluation panel adds the current score difference, so it shows the final score difference. All values move in steps of two.

### Timings (Apple M4 Pro)

| What | Debug (`opt-level = 0`) | Tests (`opt-level = 1`) | Release |
|---|---|---|---|
| Full solve of 3 × 3 (16.8 million positions) | 2.3 s | 0.36 s | 0.24 s |

`[profile.test]` uses `opt-level = 1` so that the whole test suite runs in a few seconds.

## Tests

```sh
cargo test                              # unit and integration tests
cargo test -- --ignored --nocapture     # exhaustive 3x3 checks, timings, Strong self-play, screen dumps, PNG export
UI_IMAGE_PNG_DIR=/tmp/dnb cargo test --lib -- --ignored --nocapture png   # write the board and logo images as PNG
cargo test --release -- --ignored --nocapture board_image                 # board image build time (5x5, under 2 ms)
cargo test --release -- --ignored --nocapture strong_self_play   # Strong against Easy and Normal on 4x4 and 5x5
RS_DOTS_AND_BOXES_WRITE=1 cargo test -- --ignored write_         # rewrite the UI baselines and the sample records
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The integration tests are built into a single test binary: `tests/all.rs` is the entry point and adds each file in `tests/all/` with `mod`. Add new test files there rather than directly under `tests/`. Tests of searches use a fixed depth and no time limit (`SearchLimits::depth`), because a search whose depth depends on time gives different results on slower machines; time-limited searches are only checked to return within a loose bound.

| File | What it checks |
|---|---|
| `game.rs` | Sizes, edge names round trip (also reversed), closing a box keeps the turn, two boxes with one edge, the end of the game, a draw on an even board, illegal moves |
| `solver.rs` | The table against a minimax that keeps the score and the player to move explicitly on every position of 2 × 2, 3 × 2 and 2 × 3, and against an unmemoised recursion near the end; `V(∅)` = +2, −2, −2, +2, +2 for 2 × 2, 3 × 2, 2 × 3, 4 × 2, 2 × 4 and −3 for 3 × 3; values in steps of two |
| `search.rs` | The full-depth search against the table (every 2 × 2 position, random 3 × 2, 2 × 3 and 3 × 3 positions), the capture rule and the chains-and-loops formula against the table on every position up to 4 × 2 (and 3 × 3 with `--ignored`), determinism of fixed-depth searches |
| `chains.rs` | Chains, loops and capturable boxes, the long chain rule parity, endgame values |
| `ai.rs` | Easy takes boxes and gives nothing away when it can, Strong picks only best edges on solved boards and wins 3 × 3 as the second player, every level is legal and returns in time on large boards; Strong self-play on 4 × 4 and 5 × 5 (`--ignored`) |
| `record.rs`, `record_i18n.rs` | Round trip, reversed edges and comments, every error kind with its line number, the sample records (`perfect-3x3` is best play with no blunder) and their generator; default names per language |
| `app.rs` | Title settings, drawing an edge, moving again after closing a box, cursor keys, the CPU moving again, waiting for the table, the evaluation and hint values, the background search on large boards (stale results dropped), replay navigation, `t` from a replay to the title, saving, the session tally |
| `ui.rs`, `i18n.rs` | Every board in both languages at the minimum size, the position of dots, edges, boxes and the cursor, the evaluation panel, the cursor movement rule, `Tab` / `Home` / `End`; every message translated |
| `ui_regression.rs` | The title, the game on 3 × 3 and 5 × 5 with the evaluation panel, game over and a replay at 90 × 26 still match `tests/all/ui_baseline/{en,ja}/` |
| `cli.rs` | `replay --print` output and errors, `--record-dir` / `--cols` / `--rows` with `replay` rejected, board size range |
| `about.rs` | Opening and leaving the About screen, its text fitting in 80 × 24 in both languages, and the `a About` key and version on the title screen |
| `graphics.rs` | The embedded version, keeping the image detection result in the app, the wording of every detection reason, and `graphics` without a terminal |
| `ui_images.rs` | With images on, no text dots, edges or box marks and no particles inside the board and logo images; the labels, the line under the board (cursor edge and value), the side column and the subtitle still text and unchanged; game over and replays drawn as images; the hint does not flash; images rebuilt only when their key changes |

The pixel tests are unit tests in `src/ui/board_image.rs` and `src/ui/title_image.rs`: drawn edges have pixels and edges not drawn do not, closed boxes in blue and red, the yellow last move and pale yellow turn, the cursor frame, the hint and the three evaluation colours, animation steps change both the pixels and the cache key, image sizes equal cells × cell pixels for 2 × 2, 3 × 3, 5 × 5, 5 × 2 and other boards at several cell sizes, and every logo letter has pixels.

### Strength of Strong on large boards

Strong against Easy and Normal, 10 games each with Strong first in half of them (`strong_self_play_on_large_boards`, release, Apple M4 Pro):

| Board | Opponent | Strong wins | Draws | Strong losses | Average margin |
|---|---|---|---|---|---|
| 4 × 4 | Easy | 9 | 0 | 1 | +7.0 |
| 4 × 4 | Normal | 8 | 2 | 0 | +3.4 |
| 5 × 5 | Easy | 10 | 0 | 0 | +10.0 |
| 5 × 5 | Normal | 10 | 0 | 0 | +6.8 |

The leaf estimate of the search is a guess and will be tuned together with the result band.
