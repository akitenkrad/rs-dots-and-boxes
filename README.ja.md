<p align="center"><img src="docs/assets/hero.svg" width="100%"></p>

[English](README.md) | **日本語**

# rs-dots-and-boxes

ターミナルで遊ぶ点と箱（Dots and Boxes）です．盤は箱の数で 2 × 2 から 5 × 5 まで選べます．辺が 24 本以下の盤（3 × 3 以下）は対局の開始時に全局面を解くので，CPU は完全に最善の手を指し，各辺の値も厳密に表示します．それより大きい盤は αβ 探索で推定します．評価の欄で鎖・ループ・長い鎖の規則を確かめられ，`.dnbrec` 形式の棋譜ファイルから対局を再生できます．表示は英語と日本語を切り替えられます．描画には [ratatui](https://ratatui.rs) を使っています．

## インストール

```sh
cargo install --git https://github.com/akitenkrad/rs-dots-and-boxes
```

クローンして実行する場合:

```sh
cargo run --release
```

既定の 3 × 3 の盤には 80 × 24 の端末が必要です（5 × 5 では 80 × 25）．True Color（24bit）対応の端末を推奨します．

## クイックスタート

```sh
rs-dots-and-boxes                                                  # play on 3 x 3 boxes
rs-dots-and-boxes --cols 5 --rows 5                                # the standard 5 x 5 board
rs-dots-and-boxes replay examples/records/perfect-3x3.dnbrec       # replay a game record
rs-dots-and-boxes graphics                                         # check terminal image support
```

タイトル画面で `a` を押すと About 画面（ルール，評価の読み方，難しさの違い，操作，バージョン）が開きます．`--graphics auto|kitty|sixel|iterm2|off` で端末の画像方式を選べます（既定は `auto`）．[遊び方](docs/gameplay.ja.md#端末の画像) を参照してください．

## ドキュメント

- [遊び方](docs/gameplay.ja.md) — ルール，盤の大きさ，設定，操作，評価の欄，結果画面
- [必勝法・解析・探索](docs/strategy.ja.md) — 分かっていること，鎖と長い鎖の規則，全解析と探索のしくみ
- [棋譜とリプレイ](docs/replay.ja.md) — `.dnbrec` 形式，リプレイのオプション，録画
- [開発者向け情報](docs/development.ja.md) — ソース構成とテスト

[rs-games](https://github.com/akitenkrad/rs-games)（Rust 製ターミナルゲームのコレクション）に収録する予定です．

## ライセンス

[MIT](LICENSE)
