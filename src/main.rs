use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::{Alignment, Constraint, Layout, Rect, Size};
use ratatui::widgets::Paragraph;
use rs_dots_and_boxes::app::App;
use rs_dots_and_boxes::game::{BoardSize, DEFAULT_COLS, DEFAULT_ROWS, Game, Outcome, Side, edge_name};
use rs_dots_and_boxes::graphics::{self, GraphicsPreference, TerminalPixelSize};
use rs_dots_and_boxes::i18n::{GraphicsReasonText as _, Lang, Msg};
use rs_dots_and_boxes::record::{self, Record};
use rs_dots_and_boxes::ui;
use term_graphics::image_cache::{ImageCache, place_image};
use term_graphics::terminal;

const TICK: Duration = Duration::from_millis(33);
const DEFAULT_REPLAY_INTERVAL_MS: u64 = 1_500;

#[derive(Debug, Parser)]
#[command(name = "rs-dots-and-boxes")]
struct Cli {
    /// Number of columns of boxes for a new game (2..=5).
    #[arg(long)]
    cols: Option<usize>,

    /// Number of rows of boxes for a new game (2..=5).
    #[arg(long)]
    rows: Option<usize>,

    /// Directory used when saving records from a normal game.
    #[arg(long)]
    record_dir: Option<PathBuf>,

    /// Display language.
    #[arg(long, default_value = "en", global = true, value_parser = parse_lang)]
    lang: Lang,

    /// Terminal image protocol.
    #[arg(long, default_value = "auto", global = true)]
    graphics: GraphicsPreference,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Report terminal graphics support and show a test image when available.
    Graphics,

    /// Replay a .dnbrec game record.
    Replay {
        /// Record file, or - to read from standard input.
        file: PathBuf,

        /// Automatic playback interval in milliseconds.
        #[arg(long, default_value_t = DEFAULT_REPLAY_INTERVAL_MS)]
        interval: u64,

        /// Start playback paused.
        #[arg(long)]
        paused: bool,

        /// Exit three seconds after reaching a finished record's end.
        #[arg(long)]
        exit_on_end: bool,

        /// Print the replay as text instead of starting the TUI.
        #[arg(long)]
        print: bool,
    },
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rs-dots-and-boxes: {error}");
            ExitCode::from(1)
        }
    }
}

fn execute(cli: Cli) -> Result<(), String> {
    let lang = cli.lang;
    match cli.command {
        None => {
            let size = BoardSize::new(cli.cols.unwrap_or(DEFAULT_COLS), cli.rows.unwrap_or(DEFAULT_ROWS)).map_err(|error| error.to_string())?;
            let mut app = App::with_size(size).with_lang(lang);
            app.set_record_dir(cli.record_dir.unwrap_or_else(|| PathBuf::from(".")));
            run_tui(app, cli.graphics).map_err(|error| error.to_string())
        }
        Some(Command::Graphics) => {
            if cli.cols.is_some() || cli.rows.is_some() || cli.record_dir.is_some() {
                return Err("--cols, --rows, and --record-dir cannot be used with graphics".into());
            }
            run_graphics_command(cli.graphics, lang).map_err(|error| error.to_string())
        }
        Some(Command::Replay {
            file,
            interval,
            paused,
            exit_on_end,
            print,
        }) => {
            if cli.cols.is_some() || cli.rows.is_some() || cli.record_dir.is_some() {
                return Err("--cols, --rows, and --record-dir cannot be used with replay".into());
            }
            let text = read_record_text(&file)?;
            let record = record::parse(&text).map_err(|error| format!("{}: {error}", file.display()))?;
            if print {
                io::stdout()
                    .write_all(format_replay(&record, lang).as_bytes())
                    .map_err(|error| format!("failed to write replay: {error}"))?;
                return Ok(());
            }
            let app = App::new_replay(record, Duration::from_millis(interval), paused, exit_on_end, lang);
            run_tui(app, cli.graphics).map_err(|error| error.to_string())
        }
    }
}

fn read_record_text(path: &Path) -> Result<String, String> {
    if path.as_os_str() == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|error| format!("failed to read stdin: {error}"))?;
        Ok(text)
    } else {
        std::fs::read_to_string(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
    }
}

fn parse_lang(value: &str) -> Result<Lang, String> {
    Lang::from_str(value).ok_or_else(|| "language must be 'en' or 'ja'".into())
}

fn format_replay(record: &Record, lang: Lang) -> String {
    let mut output = String::new();
    let mut game = Game::new(record.size, record.first);
    for (index, &edge) in record.moves.iter().enumerate() {
        let side = game.to_move;
        let closed = game.play(edge).expect("parsed record moves are legal");
        let _ = writeln!(
            output,
            "{}",
            lang.move_line(index + 1, record.name(side, lang), &edge_name(record.size, edge), closed)
        );
        output.push_str(&format_board(&game));
    }
    let score = lang.score(
        record.name(Side::Human, lang),
        game.score(Side::Human),
        record.name(Side::Cpu, lang),
        game.score(Side::Cpu),
    );
    match game.outcome() {
        Some(Outcome::Win(side)) => {
            let _ = writeln!(output, "{}", lang.final_score_line(&score));
            let _ = writeln!(output, "{}", lang.winner_line(record.name(side, lang)));
        }
        Some(Outcome::Draw) => {
            let _ = writeln!(output, "{}", lang.final_score_line(&score));
            output.push_str(Msg::ResultDraw.text(lang));
            output.push('\n');
        }
        None => {
            output.push_str(Msg::EndUnfinished.text(lang));
            output.push('\n');
        }
    }
    output
}

/// 盤を文字で書く．点は `+`，引いた辺は `---` と `|`，閉じた箱は人の側 `H`・CPU の側 `C`．
fn format_board(game: &Game) -> String {
    let size = game.size;
    let mut output = String::new();
    for row in 0..=size.rows {
        for col in 0..size.cols {
            output.push('+');
            output.push_str(if game.is_drawn(size.horizontal(row, col)) { "---" } else { "   " });
        }
        output.push_str("+\n");
        if row == size.rows {
            break;
        }
        for col in 0..=size.cols {
            output.push(if game.is_drawn(size.vertical(row, col)) { '|' } else { ' ' });
            if col < size.cols {
                output.push_str(match game.owner(size.box_index(row, col)) {
                    Some(Side::Human) => " H ",
                    Some(Side::Cpu) => " C ",
                    None => "   ",
                });
            }
        }
        let trimmed = output.trim_end_matches(' ').len();
        output.truncate(trimmed);
        output.push('\n');
    }
    output
}

fn run_tui(mut app: App, preference: GraphicsPreference) -> io::Result<()> {
    let (mut terminal, mut terminal_guard) = terminal::init_terminal()?;
    // 問い合わせは raw モードに入った後，イベントループが入力を読み始める前に済ませる．
    let detected = graphics::detect_stdio(preference, None);
    terminal_guard.set_graphics_mode(detected.result.mode);
    app.set_graphics_detection(detected.result);
    let result = run(&mut terminal, app);
    terminal_guard.restore()?;
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, mut app: App) -> io::Result<()> {
    let mut last_tick = Instant::now();
    while !app.should_quit {
        terminal.draw(|frame| ui::draw(frame, &app))?;
        let timeout = TICK.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Resize(_, _) => {
                    // 端末の大きさが変わったら，1 セルの画素数を求め直す．
                    if let Ok(size) = ratatui::crossterm::terminal::window_size() {
                        app.update_graphics_cell_pixels(TerminalPixelSize {
                            columns: size.columns,
                            rows: size.rows,
                            width: size.width,
                            height: size.height,
                        });
                    }
                }
                _ => {}
            }
        }
        if last_tick.elapsed() >= TICK {
            app.on_tick();
            last_tick = Instant::now();
        }
    }
    Ok(())
}

fn run_graphics_command(preference: GraphicsPreference, lang: Lang) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let detected = graphics::detect_stdio(preference, None);
        print_graphics_report(&detected, lang);
        return Ok(());
    }

    let (mut terminal, mut terminal_guard) = terminal::init_terminal()?;
    // 問い合わせは raw モードに入った後，このコマンドがキー入力を読む前に済ませる．
    let detected = graphics::detect_stdio(preference, None);
    terminal_guard.set_graphics_mode(detected.result.mode);
    let result = show_graphics_demo(&mut terminal, &detected, lang);
    terminal_guard.restore()?;
    print_graphics_report(&detected, lang);
    result
}

fn show_graphics_demo(terminal: &mut ratatui::DefaultTerminal, detected: &graphics::RuntimeDetection, lang: Lang) -> io::Result<()> {
    let size = terminal.size()?;
    let columns = size.width.saturating_sub(4).clamp(1, 40);
    let rows = size.height.saturating_sub(8).clamp(1, 12);
    let mut images = ImageCache::<()>::new(1);
    let protocol = match images.prepare(&detected.result) {
        Some(prepared) => images.get_or_build_image((), Size::new(columns, rows), || {
            graphics::make_demo_image(prepared.cell_pixels, columns, rows)
        }),
        None => None,
    };

    loop {
        terminal.draw(|frame| {
            let [report, demo, hint] = Layout::vertical([Constraint::Length(4), Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
            frame.render_widget(Paragraph::new(graphics_report_lines(detected, lang).join("\n")), report);
            if let Some(protocol) = protocol {
                let area = Rect::new(
                    demo.x + demo.width.saturating_sub(columns) / 2,
                    demo.y + demo.height.saturating_sub(rows) / 2,
                    columns.min(demo.width),
                    rows.min(demo.height),
                );
                place_image(frame.buffer_mut(), protocol, area);
            } else {
                let message = format!("{} ({})", Msg::GraphicsUnavailable.text(lang), detected.result.reason.text(lang));
                frame.render_widget(Paragraph::new(message).alignment(Alignment::Center), demo);
            }
            frame.render_widget(Paragraph::new(Msg::GraphicsDemoHint.text(lang)).alignment(Alignment::Center), hint);
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            return Ok(());
        }
    }
}

fn graphics_report_lines(detected: &graphics::RuntimeDetection, lang: Lang) -> Vec<String> {
    let cell = detected
        .result
        .cell_pixels
        .map_or_else(|| "-".to_owned(), |value| format!("{}x{} px", value.width, value.height));
    vec![
        format!("{}: {}", Msg::GraphicsModeLabel.text(lang), detected.result.mode),
        format!("{}: {cell}", Msg::GraphicsCellPixelsLabel.text(lang)),
        format!("{}: {}", Msg::GraphicsReasonLabel.text(lang), detected.result.reason.text(lang)),
    ]
}

fn print_graphics_report(detected: &graphics::RuntimeDetection, lang: Lang) {
    for line in graphics_report_lines(detected, lang) {
        println!("{line}");
    }
    let present = Msg::Yes.text(lang);
    let absent = Msg::No.text(lang);
    println!("TERM: {}", detected.environment.term.as_deref().unwrap_or("-"));
    println!("TERM_PROGRAM: {}", detected.environment.term_program.as_deref().unwrap_or("-"));
    println!("tmux: {}", if detected.environment.in_tmux { present } else { absent });
    println!("screen: {}", if detected.environment.in_screen { present } else { absent });
    println!("SSH: {}", if detected.environment.ssh { present } else { absent });
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::*;

    #[test]
    fn graphics_defaults_to_auto() {
        let cli = Cli::try_parse_from(["rs-dots-and-boxes"]).unwrap();
        assert_eq!(cli.graphics, GraphicsPreference::Auto);
        assert!(cli.command.is_none());
    }

    #[test]
    fn graphics_help_lists_the_values_without_descriptions() {
        let help = Cli::command().render_help().to_string();
        assert!(help.contains("[possible values: auto, kitty, sixel, iterm2, off]"), "{help}");
    }

    #[test]
    fn graphics_is_global_for_normal_replay_and_diagnostics() {
        let normal = Cli::try_parse_from(["rs-dots-and-boxes", "--graphics", "kitty"]).unwrap();
        assert_eq!(normal.graphics, GraphicsPreference::Kitty);

        let replay = Cli::try_parse_from(["rs-dots-and-boxes", "replay", "game.dnbrec", "--graphics", "off"]).unwrap();
        assert_eq!(replay.graphics, GraphicsPreference::Off);

        let diagnostics = Cli::try_parse_from(["rs-dots-and-boxes", "graphics", "--graphics", "sixel", "--lang", "ja"]).unwrap();
        assert_eq!(diagnostics.graphics, GraphicsPreference::Sixel);
        assert_eq!(diagnostics.lang, Lang::Ja);
        assert!(matches!(diagnostics.command, Some(Command::Graphics)));

        assert!(Cli::try_parse_from(["rs-dots-and-boxes", "--graphics", "halfblocks"]).is_err());
    }
}
