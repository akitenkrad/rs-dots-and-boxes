**English** | [日本語](gameplay.ja.md)

# Playing rs-dots-and-boxes

## Rules

The board is a grid of dots. Players take turns drawing one edge between two neighbouring dots. Whoever draws the fourth side of a box takes that box (one edge can close two boxes at once) and **must move again**; any other edge passes the turn. You never have to close a box you could close. When every edge is drawn, the player with more boxes wins. Boards with an even number of boxes (2 × 2, 4 × 2, 4 × 4, …) can end in a draw; boards with an odd number (3 × 3, 5 × 5, …) cannot.

You play **blue**, the CPU plays **red**.

## Board size and names

The board size counts **boxes**, written columns × rows: from 2 to 5 in each direction (default 3 × 3). Some books count dots instead; a 3 × 3 box board has 4 × 4 dots.

- Choose a preset on the title screen with `z`: 3×3, 2×2, 3×2, 4×3, 4×4, 5×4, 5×5.
- Or start with `--cols <N>` and `--rows <N>` for any size in range, e.g. `rs-dots-and-boxes --cols 4 --rows 2`.
- Dots are named by a column letter from the left (`a`, `b`, …) and a row number from the top (`1`, `2`, …). An edge is written as its two dots, left or top first: `a1-b1` is the top-left horizontal edge, `a1-a2` the top-left vertical edge.

## Starting a game

Run `rs-dots-and-boxes` (or `cargo run --release`) to open the title screen.

| Key | Setting | Values |
|---|---|---|
| `d` | Difficulty | Easy / Normal / Strong |
| `f` | First player | You / CPU |
| `z` | Board size (boxes) | 3×3 / 2×2 / 3×2 / 4×3 / 4×4 / 5×4 / 5×5 |
| `l` | Language | English / 日本語 |
| `a` | About screen | One-line summary, rules, how to read the evaluation, difficulty levels, controls, version and repository URL. `Esc`, `a` or `q` goes back to the title (`q` does not quit here). The About screen fits in 80 × 24 cells, whatever the board size |
| `Enter` / `Space` | Start | |
| `q` | Quit | |

The version is shown in the bottom-right corner of the title screen, e.g. `v0.1.0 (abc1234)`: the package version and the short git commit hash of the build (just the version when the hash could not be read at build time).

## Controls during a game

| Key | Action |
|---|---|
| `←` `↑` `→` `↓` | Move the cursor to the nearest edge in that direction |
| `Tab` | Switch between a horizontal and a vertical edge at the same place (horizontal → the vertical edge below-right, vertical → the horizontal edge above-right) |
| `Home` / `End` | Jump to the first / last edge of the same kind in the row |
| `Enter` / `Space` | Draw the edge under the cursor |
| `h` | Hint: flash the best edges |
| `e` | Toggle the evaluation panel |
| `s` | Save the current game as a record file (see [replay](replay.md)) |
| `n` | New game |
| `t` / `Esc` | Back to the title screen |
| `q` / `Ctrl-C` | Quit |

The cursor only stops on edges. Think of an edge as the midpoint between its two dots; an arrow moves to the edge whose midpoint is closest in that direction, then the one with the smallest sideways offset. Edges form a grid tilted by 45°, so one press goes half a step: from a horizontal edge, `↓` moves to the vertical edge just below on the left, and a second `↓` moves on to the horizontal edge one row down in the same column. Ties prefer left / up on the first press and alternate, so two presses always go straight. The cursor can rest on a drawn edge, but `Enter` does not draw it (the status says why).

The undrawn edges are marked with a faint `·`. The edge just drawn is bright yellow; when one player closed boxes and kept moving, the other edges of that turn stay light yellow. Closed boxes are filled in the owner's colour with `Y` (you) or `C` (CPU) in the middle (`自` / `C` in Japanese). New edges grow for 200 ms and boxes fill for 250 ms. When the CPU closes a box it moves again, pausing 450 ms between edges so you can follow what it took.

The side panel shows both colours, the difficulty, the score (`You 3 – CPU 2`), the boxes left and what is happening; below it a win / loss / draw tally for the session and the move log (`12. You a2-b2 +1`: `+1` is a closed box). When the game ends, the whole right-hand column becomes the result panel (see below); winning showers the screen with confetti and losing makes it rain.

## The result screen

At the end of a game the right-hand column shows, from top to bottom:

- **Headline** — who won, in the winner's colour, with a blinking frame.
- **Miniature and card** — with terminal images, a small picture of the final board on the left (each box in the colour of the player who took it); on the right, or alone without images, the score, the number of moves (edges drawn), the board size, the difficulty and the session tally.
- **Evaluation band** — one segment per edge, left to right, coloured by the position after that edge, seen from your side: blue when you are winning or ahead, grey when it is a draw or even, red when the CPU is. A triangle above a segment marks a **blunder**, in the colour of the player who drew it. Without images the band is a row of coloured `■` (`▲` for a blunder); when a long game does not fit, the first edges are left out and the row starts with `…`.
- **Legend and blunder counts** — the legend says whether the band is exact or an estimate, and below it the number of blunders of each side.
- **Keys** — `Enter` new game, `s` save, `t` title, `q` quit.

The values are final score differences (your boxes minus the CPU's at the end, with best play from both sides). On boards with up to 24 edges (3 × 3 and smaller) they are **exact** and the legend reads "solved: win / draw / loss". On larger boards they are **estimates** from searching every position 4 turns deep and the legend reads "estimate: ahead / even / behind"; "ahead" and "behind" mean a lead of two boxes or more. While the estimate is being computed (about half a second on 5 × 5) the band says "Analyzing…".

An edge is a blunder when, seen by the player who drew it, the result got worse (a win became a draw or a loss, or a draw a loss) or the value fell by **4 or more** (two boxes) compared with the best edge in that position. Losing a single box is not a blunder on its own: it is often the price of keeping control of the long chains. On estimated boards an edge is a blunder when it turns ahead into behind or the estimate falls by 4 or more. Each edge counts on its own, also when the same player draws several after closing boxes.

## The evaluation panel

Press `e` to replace the move log with the evaluation panel, and colour every undrawn edge on the board:

- **Green** — a best edge.
- **Yellow** — worse than the best, but the result (win / draw / loss) is the same.
- **Red** — the result gets worse.

The panel shows, for the player to move:

- **Cursor** and **Best** — the final score difference (yours minus the opponent's, at the end of the game with best play from both sides) after drawing the edge under the cursor and after a best edge. The value under the cursor is also printed below the board.
- **Chains / Loops** — the lengths of the chains and loops on the board, and how many boxes can be taken right now. A chain is a row of boxes with two sides left, connected through their undrawn edges; a loop is a chain that closes on itself. Chains of three or more boxes are *long*.
- **Dots + long chains** and a **guide** — the long chain rule: the first player wants the number of dots plus the number of long chains to be even, the second player wants it odd. The count uses the chains on the board now, not the chains there will be at the end, so it is only a guide; loops are not counted.

On boards with up to 24 edges (2×2, 3×2, 2×3, 4×2, 2×4 and 3×3) the values are **exact**: every position was solved when the game started (about 0.3 s for 3 × 3; the panel and hints say "Analyzing…" until it is done). On larger boards they are **estimates** from a 750 ms search and carry a `?`, e.g. `+3?`. See [strategy](strategy.md).

## Difficulty

| Level | Solved boards (≤ 24 edges) | Larger boards |
|---|---|---|
| Easy | A greedy beginner: takes every box it can, then draws an edge that gives nothing away, and when there is none, the edge that gives away the fewest boxes | The same |
| Normal | The best edge 70 % of the time, otherwise a random edge that gives nothing away | Alpha-beta, 6 moves deep, 300 ms |
| Strong | Always a best edge — perfect play | Alpha-beta with iterative deepening, no depth limit, 1 s |

Easy does not know the long chain rule: once safe edges run out it always hands over the shortest chain, which makes it a good opponent for learning how to keep control. On solved boards Normal and Strong wait for the solve to finish before their first move.

## Language

The interface is in English by default. Switch to Japanese with `l` on the title screen, or start the game with `--lang ja` (this also works for `replay`).

## Terminal images

`--graphics` chooses the terminal image protocol. It also works with `replay` and `graphics`.

| Value | Meaning |
|---|---|
| `auto` (default) | Ask the terminal at start-up and use kitty, iTerm2 or Sixel, in that order, when it supports one. No images inside tmux or GNU screen, when standard input or output is not a terminal, or when the terminal does not answer within two seconds |
| `kitty`, `sixel`, `iterm2` | Use that protocol whatever the terminal answers, also inside tmux or GNU screen. The terminal is still asked for the size of one cell in pixels; no images when standard input or output is not a terminal or when that size is unknown |
| `off` | Never use images |

When images can be used, the board and the title logo are drawn as images:

- **Board**: the dots, edges and boxes become one image; the column and row labels and the line under the board (the edge under the cursor and its value) stay text. Dots are round, drawn edges are thick grey lines, and edges not drawn yet are faint dotted lines. The last edge is thicker and yellow, and when one player drew several edges in a row (after closing boxes) the other edges of that turn are pale yellow. A closed box is filled with a rounded tile in the colour of the player who took it (you blue, the CPU red); the letters `Y` / `C` of the text board are not used. The selected edge has a white frame around it. A hint marks the best edges with a solid green line, without flashing. While the evaluation panel is open, edges not drawn yet are dashed in green (best), yellow (worse but the same result) or red (a worse result), with the final score difference written small beside each edge. A new edge grows from its left or top dot, and a closed box fills from its centre. Game over and replays use the same image; the result screen adds a miniature of the final board and the evaluation band as images (see [the result screen](#the-result-screen)), placed beside the board and never over it.
- **Title logo**: “DOTS AND BOXES” in a built-in stroke font with a soft glow (DOTS blue, AND grey, BOXES red), between a blue and a red box drawn with dots and edges, in the same three rows as the text logo. The logo does not move. When the terminal is too narrow for it, the text logo is used.

With `--graphics off`, or when images cannot be used, everything is drawn with text as before. `rs-dots-and-boxes graphics` prints the chosen protocol, the size of one cell in pixels and the reason for the choice, plus `TERM`, `TERM_PROGRAM`, tmux, screen and SSH, and shows a test image when images can be used (press any key to return). `replay --print` never asks the terminal. With kitty, images are deleted when the game exits, also on `Ctrl-C` or a crash.

## Terminal requirements

| Board | Terminal |
|---|---|
| up to 4 rows of boxes | 80 × 24 |
| 5 rows of boxes | 80 × 25 |

A smaller terminal shows a message asking you to enlarge it. A true-colour (24-bit) terminal is recommended. If box-drawing characters look misaligned in a CJK locale, set your terminal's *East Asian Ambiguous width* to 1 (narrow).
