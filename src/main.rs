mod app;
mod cheatsheet;
mod doctor;
mod exec;
mod managers;
mod paths;
mod snapshot;
mod ui;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "lazypkg",
    about = "Manage CLI tools across package managers",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Export installed packages to the snapshot file
    Export {
        /// Write to this file instead of ~/.config/lazypkg/snapshot.toml
        #[arg(short, long)]
        output: Option<std::path::PathBuf>,
    },
    /// Install packages from a snapshot that are missing on this machine
    Import {
        /// Path to snapshot file (default: ~/.config/lazypkg/snapshot.toml)
        file: Option<std::path::PathBuf>,
        /// Show what would be installed, then exit without changing anything
        #[arg(long)]
        dry_run: bool,
        /// Don't ask for confirmation (for scripts and non-interactive shells)
        #[arg(short, long)]
        yes: bool,
    },
    /// Compare this machine with a snapshot (changes nothing)
    Diff {
        /// Path to snapshot file (default: ~/.config/lazypkg/snapshot.toml)
        file: Option<std::path::PathBuf>,
    },
    /// Check this machine for problems (PATH, missing tools, broken snapshot…)
    Doctor,
    /// List all installed packages
    List {
        /// Only show packages from this package manager
        #[arg(long)]
        manager: Option<String>,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {:#}", e);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    if cli.command.is_some() {
        for warning in managers::manager_warnings() {
            eprintln!("warning: ignoring manager definition {}", warning);
        }
    }
    match cli.command {
        Some(Commands::Export { output }) => cmd_export(output),
        Some(Commands::Import { file, dry_run, yes }) => cmd_import(file, dry_run, yes),
        Some(Commands::Diff { file }) => cmd_diff(file),
        Some(Commands::Doctor) => cmd_doctor(),
        Some(Commands::List { manager }) => cmd_list(manager),
        None => run_tui().map(|()| ExitCode::SUCCESS),
    }
}

fn cmd_export(output: Option<std::path::PathBuf>) -> Result<ExitCode> {
    let report = match output {
        Some(path) => snapshot::export::export_to(&path)?,
        None => snapshot::export::export_snapshot()?,
    };
    for (manager, count) in &report.exported {
        println!("  {:<6} {} packages", manager, count);
    }
    for warning in &report.warnings {
        eprintln!("warning: {}", warning);
    }
    if let Some(bak) = &report.backup {
        println!("Previous snapshot backed up to: {}", bak.display());
    }
    println!("Snapshot exported to: {}", report.path.display());
    Ok(ExitCode::SUCCESS)
}

/// The snapshot to read: `file`, or the default one. Errors if it doesn't exist.
fn snapshot_path(file: Option<std::path::PathBuf>) -> Result<std::path::PathBuf> {
    let path = match file {
        Some(p) => p,
        None => snapshot::export::default_snapshot_path()?,
    };
    if !path.exists() {
        anyhow::bail!(
            "snapshot file not found: {} (create one with `lazypkg export`)",
            path.display()
        );
    }
    Ok(path)
}

/// Show which packages were translated to this machine's system manager.
fn print_translation(report: &snapshot::translate::TranslationReport) {
    let Some(target) = &report.target else {
        return;
    };
    if report.translated.is_empty() {
        return;
    }
    println!(
        "Translated to {} (the package manager on this machine):",
        target
    );
    for (from, name, to) in &report.translated {
        if name == to {
            println!("  [{}] {}", from, name);
        } else {
            println!("  [{}] {} → {}", from, name, to);
        }
    }
}

fn cmd_import(file: Option<std::path::PathBuf>, dry_run: bool, yes: bool) -> Result<ExitCode> {
    let path = snapshot_path(file)?;
    let mut snap = snapshot::import::read_snapshot(&path)?;
    let translation = snapshot::translate::apply(&mut snap);
    if !translation.translated.is_empty() {
        print_translation(&translation);
        println!();
    }
    let mut plan = snapshot::import::compute_plan(&snap);
    plan.skipped.extend(translation.skipped());

    for (manager, reason) in &plan.skipped {
        eprintln!("skipped [{}]: {}", manager, reason);
    }

    if plan.diffs.is_empty() {
        if plan.skipped.is_empty() {
            println!("All packages already installed. Nothing to do.");
            return Ok(ExitCode::SUCCESS);
        }
        println!("Nothing else to install.");
        return Ok(ExitCode::from(2));
    }

    let total: usize = plan.diffs.iter().map(|d| d.missing_tools.len()).sum();
    println!("Missing packages to install ({}):", total);
    for diff in &plan.diffs {
        for tool in &diff.missing_tools {
            match diff.sources.get(tool) {
                Some(source) => println!("  [{}] {}  (from {})", diff.manager, tool, source),
                None => println!("  [{}] {}", diff.manager, tool),
            }
        }
    }

    if dry_run {
        println!("\nDry run: nothing was installed.");
        return Ok(ExitCode::SUCCESS);
    }

    if !yes {
        if !std::io::stdin().is_terminal() {
            anyhow::bail!(
                "stdin is not a terminal; re-run with --yes to install without confirmation"
            );
        }
        print!("\nInstall {} missing packages? [y/N] ", total);
        std::io::stdout().flush()?;
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        if !matches!(input.trim().to_lowercase().as_str(), "y" | "yes") {
            println!("Aborted.");
            return Ok(ExitCode::SUCCESS);
        }
    }

    let summary = snapshot::import::install_missing(&plan.diffs, |manager, tool, cmd| {
        println!("\n==> [{}] {}\n$ {}", manager, tool, cmd.display());
    });

    println!();
    for pkg in &summary.installed {
        println!("  ✓ {}", pkg);
    }
    for (pkg, err) in &summary.failed {
        println!("  ✗ {}: {}", pkg, err);
    }
    println!(
        "\nInstalled {}, failed {}, skipped managers {}.",
        summary.installed.len(),
        summary.failed.len(),
        plan.skipped.len()
    );

    // 0 = everything done, 2 = partial (some failed or skipped)
    if summary.failed.is_empty() && plan.skipped.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(2))
    }
}

fn cmd_diff(file: Option<std::path::PathBuf>) -> Result<ExitCode> {
    let path = snapshot_path(file)?;
    let mut snap = snapshot::import::read_snapshot(&path)?;
    let translation = snapshot::translate::apply(&mut snap);
    let mut report = snapshot::diff::compute_diff(&snap);
    report.skipped.extend(translation.skipped());

    println!("Comparing this machine with {}", path.display());
    let meta = &snap.meta;
    if !meta.hostname.is_empty() || !meta.date.is_empty() {
        let from = [meta.hostname.as_str(), meta.date.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        println!("(snapshot from {})", from);
    }
    if !translation.translated.is_empty() {
        println!();
        print_translation(&translation);
    }

    if report.managers.is_empty() {
        println!("\nThis machine matches the snapshot.");
    } else {
        println!("\n  - in the snapshot, missing here   (`lazypkg import` installs these)");
        println!("  + only on this machine           (`lazypkg export` adds these)");
        for diff in &report.managers {
            println!("\n{}", diff.manager);
            for tool in &diff.missing_here {
                println!("  - {}", tool);
            }
            for tool in &diff.only_here {
                println!("  + {}", tool);
            }
        }
        println!(
            "\n{} missing here, {} only on this machine.",
            report.missing_count(),
            report.only_here_count()
        );
    }

    for (manager, reason) in &report.skipped {
        eprintln!("skipped [{}]: {}", manager, reason);
    }
    // 2 = some managers couldn't be compared, so the result is incomplete.
    Ok(if report.skipped.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}

fn cmd_doctor() -> Result<ExitCode> {
    let checks = doctor::run();
    for check in &checks {
        let mark = match check.level {
            doctor::Level::Ok => "✓",
            doctor::Level::Warn => "⚠",
            doctor::Level::Fail => "✗",
        };
        println!("{} {}", mark, check.title);
        if !check.fix.is_empty() {
            println!("    {}", check.fix);
        }
    }
    let warnings = checks
        .iter()
        .filter(|c| c.level == doctor::Level::Warn)
        .count();
    let failures = checks
        .iter()
        .filter(|c| c.level == doctor::Level::Fail)
        .count();
    if warnings + failures == 0 {
        println!("\nEverything looks good.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("\n{} warning(s), {} problem(s).", warnings, failures);
    Ok(ExitCode::from(2))
}

fn cmd_list(filter: Option<String>) -> Result<ExitCode> {
    let all = managers::all_managers();
    if let Some(name) = &filter {
        if !all.iter().any(|m| m.name() == name) {
            let known: Vec<&str> = all.iter().map(|m| m.name()).collect();
            anyhow::bail!("unknown manager '{}' (known: {})", name, known.join(", "));
        }
    }

    let mut had_error = false;
    for mgr in all.iter().filter(|m| m.is_available()) {
        if filter.as_deref().is_some_and(|f| f != mgr.name()) {
            continue;
        }
        match mgr.list_installed() {
            Ok(tools) => {
                for tool in tools {
                    match tool.version {
                        Some(v) => println!("{}: {}@{}", tool.manager, tool.name, v),
                        None => println!("{}: {}", tool.manager, tool.name),
                    }
                }
            }
            Err(e) => {
                had_error = true;
                eprintln!("error listing {} packages: {:#}", mgr.name(), e);
            }
        }
    }
    Ok(if had_error {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
}

// ── TUI ──────────────────────────────────────────────────────────────────

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

type Term = Terminal<CrosstermBackend<std::io::Stdout>>;

fn run_tui() -> Result<()> {
    if !std::io::stdout().is_terminal() {
        anyhow::bail!("the interactive UI needs a terminal; use `lazypkg list` for scripts");
    }

    // Restore the terminal if anything panics, so the shell isn't left broken.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            std::io::stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        original_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    if let Err(e) = execute!(stdout, EnterAlternateScreen, EnableMouseCapture) {
        let _ = disable_raw_mode();
        return Err(e.into());
    }
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let mut app = app::App::new();
    app.load_tools();
    let result = run_app(&mut terminal, &mut app);

    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let _ = terminal.show_cursor();
    result
}

fn run_app(terminal: &mut Term, app: &mut app::App) -> Result<()> {
    loop {
        app.handle_events();
        app.tick_spinner();
        app.maybe_clear_status();
        ui::draw(terminal, app)?;

        // A confirmed action that needs root: hand the terminal to the command
        // so its password prompt and output are visible, then come back.
        if let Some((tool, cmd)) = app.pending_interactive.take() {
            let result = run_suspended(terminal, &cmd)?;
            app.finish_uninstall(tool, result);
            continue;
        }

        if event::poll(std::time::Duration::from_millis(50))? {
            match event::read()? {
                // Only react to presses: some terminals also report repeats/releases.
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if app.handle_key(key) {
                        return Ok(());
                    }
                }
                Event::Mouse(mouse) => {
                    // Same layout function `ui::draw` uses, so hits match the screen.
                    let size = terminal.size()?;
                    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                    let panels = ui::layout::create_layout(area);
                    app.handle_mouse(mouse, &panels);
                }
                _ => {}
            }
        }
    }
}

/// Leave the TUI, run `cmd` attached to the real terminal, wait for Enter, and
/// restore the TUI. Outer `Err` = terminal failure; inner = the command's result.
fn run_suspended(terminal: &mut Term, cmd: &exec::Cmd) -> Result<Result<(), String>> {
    disable_raw_mode()?;
    // Mouse capture off, or clicks would type escape codes into the password prompt.
    execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen,
        crossterm::cursor::Show
    )?;

    println!(
        "\nlazypkg needs administrator rights for this action:\n\n  $ {}\n",
        cmd.display()
    );
    let result = exec::run_interactive(cmd).map_err(|e| format!("{:#}", e));
    match &result {
        Ok(()) => println!("\n✓ Done."),
        Err(e) => println!("\n✗ {}", e),
    }
    print!("\nPress Enter to return to lazypkg…");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);

    enable_raw_mode().context("failed to re-enter raw mode")?;
    execute!(
        terminal.backend_mut(),
        EnterAlternateScreen,
        EnableMouseCapture
    )?;
    terminal.clear()?;
    Ok(result)
}
