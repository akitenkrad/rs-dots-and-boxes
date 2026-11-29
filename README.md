<p align="center"><img src="docs/assets/hero.svg" width="100%"></p>

**English** | [日本語](README.ja.md)

# rs-dots-and-boxes

Dots and Boxes in your terminal, on any board from 2 × 2 to 5 × 5 boxes. Boards with up to 24 edges (3 × 3 and smaller) are solved completely when a game starts, so the CPU can play perfectly and every edge shows its exact value; larger boards are searched with alpha-beta. See chains, loops and the long chain rule in the evaluation panel, and replay recorded games from `.dnbrec` files. The interface is in English or Japanese. Built with [ratatui](https://ratatui.rs).

## Install

```sh
cargo install --git https://github.com/akitenkrad/rs-dots-and-boxes
```

Or from a clone:

```sh
cargo run --release
```

The default 3 × 3 board needs an 80 × 24 terminal (80 × 25 for 5 × 5); true colour (24-bit) is recommended.

## Quick start

```sh
rs-dots-and-boxes                                                  # play on 3 x 3 boxes
rs-dots-and-boxes --cols 5 --rows 5                                # the standard 5 x 5 board
rs-dots-and-boxes replay examples/records/perfect-3x3.dnbrec       # replay a game record
rs-dots-and-boxes graphics                                         # check terminal image support
```

Press `a` on the title screen to open the About screen (rules, how to read the evaluation, difficulty levels, controls and version). `--graphics auto|kitty|sixel|iterm2|off` chooses the terminal image protocol (default `auto`); see [gameplay](docs/gameplay.md#terminal-images).

## Documentation

- [Playing rs-dots-and-boxes](docs/gameplay.md) — rules, board size, settings, controls, the evaluation panel and the result screen
- [Strategy, analysis and search](docs/strategy.md) — what is known, chains and the long chain rule, how the board is solved and searched
- [Game records and replay](docs/replay.md) — the `.dnbrec` format, replay options and recording videos
- [Development](docs/development.md) — source layout and tests

To be included in [rs-games](https://github.com/akitenkrad/rs-games), a collection of terminal games written in Rust.

## License

[MIT](LICENSE)
