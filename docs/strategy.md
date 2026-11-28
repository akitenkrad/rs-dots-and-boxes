**English** | [日本語](strategy.ja.md)

# Strategy, analysis and search

## What is known

| Board (boxes) | Result with perfect play | Source |
|---|---|---|
| 2 × 2 | First player wins 3–1 | Computed by rs-dots-and-boxes |
| 3 × 2 / 2 × 3 | Second player wins 4–2 | Computed by rs-dots-and-boxes |
| 4 × 2 / 2 × 4 | First player wins 5–3 | Computed by rs-dots-and-boxes |
| 3 × 3 | Second player wins 6–3 | Barker and Korf (2012); rs-dots-and-boxes computes the same value |
| 4 × 5 | Draw | Barker and Korf (2012), about ten days of alpha-beta search |

The tests fix the computed values (`tests/all/solver.rs`), and the 3 × 3 value agrees with the published one. Results for other boards larger than 3 × 3 are not listed here because they could not be confirmed from a primary source.

## Chains, loops and control

Early in a game both players draw *safe* edges, which do not give a box away (they do not make a third side). Eventually every remaining edge gives something away, and the board falls apart into **chains** (rows of boxes with two sides left) and **loops** (chains that close on themselves).

Whoever has to open a long chain (three or more boxes) usually loses it. The player who takes it does not have to take everything: by taking all but the last two boxes and then drawing the edge at the far end, they leave a two-box *domino* for the opponent, who takes it and must open the next chain. This **double-dealing** move costs two boxes (four for a loop) and keeps **control**. With control you take every long chain but give back two or four boxes from each one except the last.

The **long chain rule** (Berlekamp, *The Dots and Boxes Game*, 2000) says who will get control: the first player wants the number of dots plus the number of long chains at the end to be **even**, the second player wants it **odd**. On 3 × 3 boxes there are 16 dots, so the first player wants an even number of long chains. The evaluation panel prints this count with the chains on the board *now*; chains can still grow, merge or be broken, so it is only a guide.

Short chains (one or two boxes) are given away without double-dealing. A two-box chain is best opened in the middle (the *hard-hearted handout*): then the opponent cannot decline it.

## How small boards are solved

The value of a position is the score difference of the **boxes still to be won**, from the point of view of the player to move, with best play from both sides. The boxes already taken do not count. Because both players have the same moves, this value depends only on the set of drawn edges `S`, not on the score or on who is to move:

```text
V(all edges) = 0
V(S) = max over undrawn e of   c(S,e) + V(S ∪ {e})   if e closes c > 0 boxes (same player moves again)
                               −V(S ∪ {e})           otherwise (the turn passes)
```

The final score difference for the player to move is the current difference plus `V(S)`. Values move in steps of two, because a box changing hands changes the difference by two.

`S ∪ {e}` is always a larger number than `S`, so the table is filled by running `S` from `2^p − 1` down to 0 — the values it needs are always ready. One byte per position: 4 KiB for 2 × 2 and 16 MiB for 3 × 3 (24 edges, 16.8 million positions). Symmetry is not used. This is done for boards with up to 24 edges — 2 × 2, 3 × 2, 2 × 3, 4 × 2, 2 × 4 and 3 × 3 — on a background thread when a game starts, once per board size per session. The next board, 5 × 2 with 27 edges, would need 128 MiB and several seconds.

## How larger boards are searched

`src/search.rs` searches with negamax, alpha-beta pruning, a transposition table and iterative deepening, using the same value as the table.

- **Closing a box does not change sides**: its value is added, not negated, and it does not count towards the depth. Only edges that pass the turn count.
- **Transposition table**: keyed by the set of drawn edges only, with a lower and an upper bound and a depth, keeping the deeper entry (2^20 entries).
- **Captures**: when a box can be taken, the search follows the run of boxes that starts there. If there is nothing to double-deal (one box on its own, or two or three boxes that can be taken from both ends), or if taking the first box still leaves the choice for later (three or more boxes open at one end, five or more open at both ends), it only takes. Otherwise (two boxes open at one end, four open at both ends) it tries both taking and the double-dealing move.
- **Endgames with only chains and loops** (every box has two sides left or none) are solved exactly by a small recursion over the lengths: the player to move opens a component, the other takes all of it or all but two (four for a loop) and keeps control.
- **Move order**: the table's best move, then safe edges from the centre outwards, then edges that give away the fewest boxes.
- **Leaf estimate** (a guess, to be tuned): ± the number of boxes in long chains and loops minus four for each of them after the first, positive when the long chain rule is on the side of the player to move.

A value is shown without `?` only when the search reached the end of the game along every line it used.

| Difficulty | Solved boards | Larger boards |
|---|---|---|
| Easy | Greedy beginner: takes boxes, then safe edges, then the edge that gives away the fewest boxes | The same |
| Normal | Best edge 70 % of the time, otherwise a safe edge | Depth 6, 300 ms |
| Strong | Always a best edge | No depth limit, 1000 ms |

## Verification

- The table agrees with a straightforward minimax that keeps the score and the player to move explicitly (memoised on edges, both scores and the player) on **every** position of 2 × 2, 3 × 2 and 2 × 3, for the position value and for every move; and with an unmemoised recursion on random positions with eight edges left on 2 × 2 to 4 × 2.
- `V(∅)`: 2 × 2 = +2, 3 × 2 = 2 × 3 = −2, 4 × 2 = 2 × 4 = +2, 3 × 3 = −3.
- The capture rule above never drops the best move: checked against the table on every position of 2 × 2 to 4 × 2, and of 3 × 3 (16.8 million positions, `--ignored`).
- The chains-and-loops formula equals the table on every such position of the same boards.
- The full-depth search equals the table on every 2 × 2 position, 200 random 3 × 2 and 2 × 3 positions and 200 random 3 × 3 midgames, and a fixed-depth search always returns the same result.

## References

- Elwyn R. Berlekamp. *The Dots and Boxes Game: Sophisticated Child's Play*. A K Peters, 2000.
- Joseph K. Barker and Richard E. Korf. "Solving Dots-And-Boxes." *AAAI-12*, pp. 414–419, 2012. doi:10.1609/aaai.v26i1.8144
- Elwyn R. Berlekamp, John H. Conway, Richard K. Guy. *Winning Ways for your Mathematical Plays*, Vol. 2, Chapter 16. Academic Press, 1982.
- Daniel Allcock. "Best play in Dots and Boxes endgames." arXiv:1811.10747, 2018.
