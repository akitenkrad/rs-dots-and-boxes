//! 結合テストの入口．テストは `tests/all/` に置き，ここに `mod` で足す（実行ファイルを増やさない）．

#[path = "all/about.rs"]
mod about;

#[path = "all/ai.rs"]
mod ai;

#[path = "all/app.rs"]
mod app;

#[path = "all/chains.rs"]
mod chains;

#[path = "all/cli.rs"]
mod cli;

#[path = "all/game.rs"]
mod game;

#[path = "all/graphics.rs"]
mod graphics;

#[path = "all/i18n.rs"]
mod i18n;

#[path = "all/record.rs"]
mod record;

#[path = "all/record_i18n.rs"]
mod record_i18n;

#[path = "all/search.rs"]
mod search;

#[path = "all/solver.rs"]
mod solver;

#[path = "all/ui.rs"]
mod ui;

#[path = "all/ui_images.rs"]
mod ui_images;

#[path = "all/ui_regression.rs"]
mod ui_regression;

#[path = "all/analysis.rs"]
mod analysis;

#[path = "all/result_images.rs"]
mod result_images;

#[path = "all/result_screen.rs"]
mod result_screen;
