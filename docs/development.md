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
| `src/analysis.rs` | The result band: the value of every position after an edge as the final score difference seen by one player (exact from the table on solved boards, a fixed-depth search on larger ones), its three standings, the blunder rule and blunder counts. Independent of the UI |
| `src/ai.rs` | Difficulty levels, CPU move selection and a small xorshift RNG |
| `src/record.rs` | Reading and writing `.dnbrec` records, and rebuilding the position after any number of edges |
| `src/i18n.rs` | English and Japanese text for everything the user sees |
| `src/app.rs` | Screens (title, About, game), input and the edge cursor, normal and replay modes (including `t` from a replay to the title), the solve, the CPU and analysis searches and the result band on background threads, the stroke animation, session tally, confetti and rain |
| `src/ui/mod.rs` | Drawing (including the About screen and the version on the title screen), and the terminal size needed for a given board. Uses the images below when the terminal can show them, and text otherwise |
| `src/ui/board_image.rs` | The dots, edges and boxes as one image: the background, the faint dotted marks of the edges and the dots (drawn once per board size and cell size), drawn edges (the last one yellow and thicker, the rest of that turn pale yellow), boxes in the colour of their owner, the cursor frame, hint lines, the evaluation dashes and values, and the growing edge and filling box. Cached by board state, size, cursor, the last turn, hints, shown evaluation colours and values, quantised animation progress and cell size |
| `src/ui/result_image.rs` | The result screen images: a miniature of the final position (boxes in the owner's colour, drawn edges, dots) and the evaluation band (one segment per edge in the standing's colour, a triangle in the mover's colour above each blunder, the last moves only when the band is too narrow). Cached by contents, cell size and size in cells |
| `src/ui/title_image.rs` | The “DOTS AND BOXES” title logo as one image in the stroke font of term-graphics, between a blue and a red box, cached by cell size and size in cells |
| `src/build_info.rs` | The version string `v0.1.0 (abc1234)` shown on the title and About screens |
| `src/graphics.rs` | Re-exports the terminal image detection of term-graphics; the reasons are worded in `i18n.rs` |

The solve, the CPU, the evaluation panel and the estimated result band run on background threads. Each CPU or analysis request carries the current game's ID, so a result that arrives after you start a new game, move in a replay or go back to the title is discarded. The result band is computed once when the game ends (in a replay, when the last position is reached): on solved boards it is read from the table at once, otherwise a worker thread computes it while the panel says "Analyzing…"; moving in the replay, `t` and a new game drop it, and a band that arrives later is ignored. While the table of a solved board is being built, Normal and Strong wait for it and the evaluation panel and hints show "Analyzing…"; Easy does not use the table and does not wait.

### Values and their sign

Every value — in the table, in the search and in `EdgeEvaluation` — is a score difference from the point of view of the player to move. The table and the search hold the difference of the **boxes still to be won** (the boxes already taken are not included), which depends only on the set of drawn edges. An edge that closes a box adds its boxes and keeps the sign, because the same player moves again; any other edge negates. The evaluation panel adds the current score difference, so it shows the final score difference. All values move in steps of two.

### Timings (Apple M4 Pro)

| What | Debug (`opt-level = 0`) | Tests (`opt-level = 1`) | Release |
|---|---|---|---|
| Full solve of 3 × 3 (16.8 million positions) | 2.3 s | 0.36 s | 0.24 s |

`[profile.test]` uses `opt-level = 1` so that the whole test suite runs in a few seconds.

### The result band: estimate depth and thresholds

On boards with up to 24 edges every point of the result band is the exact value from the table. On larger boards each position after an edge is searched to a fixed depth with no time limit (`analysis::ESTIMATE_DEPTH`, counted in turn changes; closing edges are free), and the value is the current score difference plus the best value of that search. The constants were chosen by printing the evaluation column of every sample record and of four random 5 × 5 self-play games (one edge in four random, the rest Easy) at depths 2, 3, 4 and 6 (`dump_estimate_columns`, release, Apple M4 Pro). Mean time per position and the number of blunders the rule marks:

| Game (5 × 5 unless noted) | d2 | d3 | d4 | d6 |
|---|---|---|---|---|
| `standard-5x5` | 0.7 ms · 0 | 1.3 ms · 20 | 8.3 ms · 2 | 286 ms · 2 |
| `unfinished` (4 × 3) | 0.3 ms · 1 | 0.5 ms · 4 | 2.0 ms · 2 | 22 ms · 3 |
| random 1 | 0.5 ms · 9 | 1.5 ms · 32 | 9.5 ms · 10 | 301 ms · 11 |
| random 2 | 0.4 ms · 6 | 1.2 ms · 23 | 8.2 ms · 6 | 296 ms · 4 |
| random 3 | 0.4 ms · 8 | 1.4 ms · 25 | 9.9 ms · 8 | 386 ms · 10 |
| random 4 | 0.4 ms · 8 | 1.6 ms · 31 | 9.2 ms · 8 | 273 ms · 8 |

The middle of `standard-5x5`, seen by the first player (▲ = marked as a blunder with a drop of 4):

| Move | Side | Edge | d2 | d3 | d4 | d6 |
|---|---|---|---|---|---|---|
| 9 | You | `e1-f1` | +4 | +4 | +4 | +2 |
| 10 | CPU | `a2-b2` | +4 | +4 | +2 | −3 |
| 11 | You | `d2-e2` | +4 | −4 ▲ | 0 | +1 |
| 12 | CPU | `e6-f6` | +4 | +4 ▲ | −3 | −3 |
| 13 | You | `a3-b3` | +4 | −4 ▲ | +1 | +1 |
| 14 | CPU | `a3-a4` | +4 | +4 ▲ | −3 | −3 |
| 17 | You | `d3-e3` | +4 | −3 ▲ | +3 | +3 |
| 18 | CPU | `c1-c2` | −3 | +3 ▲ | −1 | −3 |
| 21 | You | `e3-f3` | +3 | −3 ▲ | +3 | +4 |
| 22 | CPU | `d4-e4` | −2 | +4 ▲ | −3 | −5 |
| 23 | You | `d5-e5` | +4 | −3 ▲ | +4 | +5 |
| 24 | CPU | `c2-c3` | −2 | +6 ▲ | −6 | −6 |
| 25 | You | `b4-c4` | +6 | −9 ▲ | +6 | +7 |
| 26 | CPU | `a6-b6` | −5 | +7 ▲ | −5 | −6 |
| 27 | You | `a5-b5` | +7 | −8 ▲ | +6 | −9 |
| 28 | CPU | `f4-f5` | −3 | +10 ▲ | −9 | −9 |
| 29 | You | `f5-f6` | +10 | −13 ▲ | −13 ▲ | −13 ▲ |
| 30 | CPU | `b4-b5` | +11 (exact) | +11 ▲ | +11 ▲ | +11 ▲ |

- **`ESTIMATE_DEPTH = 4`.** At odd depths the value flips sign on every edge, because the last searched turn always belongs to the other player; depth 3 marks 20–32 blunders per game, nearly every edge of the middle game. Depth 2 is fast but misses the collapse at edge 29 that depths 4 and 6 both see (+10 against −13). Depth 6 agrees with depth 4 on the blunders but takes about 300 ms per position, six times the 50 ms budget. Depth 4 takes 8.8 ms per position on average and 42.9 ms at worst over 300 positions (`estimate_band_time`), so a 60-edge band takes about 0.5–0.6 s on the worker thread.
- **`AHEAD_MARGIN = 4`** (the design started from 2). Even at even depths the estimate makes the player to move look about 3 boxes worse in the middle game, so the value swings between about +3 and −3 from one edge to the next (edges 11–23 above). With a margin of 2 the band would change colour on every edge; with 4 those swings stay "even" and only leads of two boxes or more are shown as ahead or behind. Larger swings late in the middle game (±5 to ±9) still show; the legend says "estimate".
- **`ESTIMATE_BLUNDER_DROP = 4`**, the same as on solved boards. The swing above moves the value *up* for the player who just moved, so it never produces a drop. Every estimated blunder in the six games is a real collapse that the following exact values confirm (edge 29 of `standard-5x5`: −9 to −13, and the exact +11 after edge 30). A drop of 2 would mark the ordinary one-box sacrifices too.
- When both values are exact (the search read to the end, or the game is over), the rule for solved boards applies.

Blunders in the sample records (seen by the first player; values are final score differences):

| Record | Blunders |
|---|---|
| `perfect-3x3` | None: both sides play a best edge, every point is −3 for the first player |
| `small-2x2` | Edge 3 (`b1-c1`, Alice): +2 → 0, a won game becomes a draw. Edge 4 (`c2-c3`, Bob): the draw becomes a four-box loss for Bob (+4 for Alice). Edge 5 (`a1-a2`, Alice): +4 → 0, back to a draw |
| `standard-5x5` | Edge 29 (`f5-f6`, Alice): the estimate falls from −9 to −13. Edge 30 (`b4-b5`, Bob): Bob gives away the game; the exact value is +11 for Alice from here on |
| `unfinished` | Edge 13 (`a2-b2`, CPU): from an estimated +2 to an exact −4 for the CPU. Edge 14 (`c2-c3`, the human side): from +4 to −2 for the human side, a win thrown away |

## Tests

```sh
cargo test                              # unit and integration tests
cargo test -- --ignored --nocapture     # exhaustive 3x3 checks, timings, Strong self-play, screen dumps, PNG export
UI_IMAGE_PNG_DIR=/tmp/dnb cargo test --lib -- --ignored --nocapture png   # write the board and logo images as PNG
UI_IMAGE_PNG_DIR=/tmp/dnb cargo test --test all -- --ignored --nocapture result_image_png_export   # the result miniature and band
cargo test --release --test all -- --ignored --nocapture estimate_band_time dump_estimate_columns   # estimate timing and evaluation columns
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
| `analysis.rs` | Every point of the band against a per-move evaluation written separately (the table on solved boards, a fixed-depth search on larger ones), for every sample record and both points of view; the last point of a finished game is the real score difference; the blunders of each sample record (`perfect-3x3` has none); the boundaries of the blunder rule (a worse result is a blunder even at a drop of 2, a drop of 4 is a blunder, a drop of 2 is not, a move from a lost position is not unless it loses 4 or more); a closing edge keeps the player and the sign |
| `chains.rs` | Chains, loops and capturable boxes, the long chain rule parity, endgame values |
| `ai.rs` | Easy takes boxes and gives nothing away when it can, Strong picks only best edges on solved boards and wins 3 × 3 as the second player, every level is legal and returns in time on large boards; Strong self-play on 4 × 4 and 5 × 5 (`--ignored`) |
| `record.rs`, `record_i18n.rs` | Round trip, reversed edges and comments, every error kind with its line number, the sample records (`perfect-3x3` is best play with no blunder) and their generator; default names per language |
| `app.rs` | Title settings, drawing an edge, moving again after closing a box, cursor keys, the CPU moving again, waiting for the table, the evaluation and hint values, the background search on large boards (stale results dropped), the result band (at once on solved boards, on a worker thread with "Analyzing…" on larger ones, dropped by `t`, a new game or a move in a replay and recomputed at the last position), replay navigation, `t` from a replay to the title, saving, the session tally |
| `ui.rs`, `i18n.rs` | Every board in both languages at the minimum size, the position of dots, edges, boxes and the cursor, the evaluation panel, the cursor movement rule, `Tab` / `Home` / `End`; every message translated |
| `result_screen.rs` | The result panel at 90 × 26 in both languages, normal and replay: every word and key fits, the card, the legend (solved or estimate), "Analyzing…", one text mark per edge with `▲` for blunders and `…` for long games, blunder counts per side; with images the miniature and band stay inside the panel and never overlap the board image on several boards and terminal sizes; `←` from the last position of a replay brings back the side column |
| `result_images.rs` | Pixels: miniature boxes in their owner's colour, band segments in the colour of their standing, a triangle in the mover's colour above each blunder, image sizes = cells × cell pixels, trimming long bands, the cache; PNG export (`--ignored`) |
| `ui_regression.rs` | The title, the game on 3 × 3 and 5 × 5 with the evaluation panel, game over and a replay at 90 × 26 still match `tests/all/ui_baseline/{en,ja}/` |
| `cli.rs` | `replay --print` output and errors, `--record-dir` / `--cols` / `--rows` with `replay` rejected, board size range |
| `about.rs` | Opening and leaving the About screen, its text fitting in 80 × 24 in both languages, and the `a About` key and version on the title screen |
| `graphics.rs` | The embedded version, keeping the image detection result in the app, the wording of every detection reason, and `graphics` without a terminal |
| `ui_images.rs` | With images on, no text dots, edges or box marks and no particles inside the board and logo images; the labels, the line under the board (cursor edge and value), the side column (outside the result panel at game over) and the subtitle still text and unchanged; game over and replays drawn as images; the hint does not flash; images rebuilt only when their key changes |

The pixel tests are unit tests in `src/ui/board_image.rs` and `src/ui/title_image.rs`: drawn edges have pixels and edges not drawn do not, closed boxes in blue and red, the yellow last move and pale yellow turn, the cursor frame, the hint and the three evaluation colours, animation steps change both the pixels and the cache key, image sizes equal cells × cell pixels for 2 × 2, 3 × 3, 5 × 5, 5 × 2 and other boards at several cell sizes, and every logo letter has pixels.

### Strength of Strong on large boards

Strong against Easy and Normal, 10 games each with Strong first in half of them (`strong_self_play_on_large_boards`, release, Apple M4 Pro):

| Board | Opponent | Strong wins | Draws | Strong losses | Average margin |
|---|---|---|---|---|---|
| 4 × 4 | Easy | 9 | 0 | 1 | +7.0 |
| 4 × 4 | Normal | 8 | 2 | 0 | +3.4 |
| 5 × 5 | Easy | 10 | 0 | 0 | +10.0 |
| 5 × 5 | Normal | 10 | 0 | 0 | +6.8 |

The leaf estimate of the search is a guess. The result band uses it as it is; see the estimate depth and thresholds above.
