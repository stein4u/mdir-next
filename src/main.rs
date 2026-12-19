#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod action;
mod app;
mod config;
mod event;
mod fs;
mod inspect;
mod ui;
mod viewer;
mod worker;

use std::io::{self, BufWriter, Stdout, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::Context;
use app::{App, Effect};
use crossbeam_channel::unbounded;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, SetTitle, disable_raw_mode, enable_raw_mode, size,
};
use std::sync::atomic::AtomicU64;
use worker::{IoRequest, IoUpdate};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("mdir-next: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    if !io::IsTerminal::is_terminal(&io::stdout()) {
        anyhow::bail!("터미널에서 실행해 주세요. 파이프에 연결하면 화면을 그릴 수 없습니다.");
    }

    let (config, warning) = config::load();
    let (left, right) = initial_paths()?;
    let mut app = App::new(left, right, &config, warning);

    let mut terminal = setup_terminal()?;
    // 창이 뜨면서 밀려 들어오는 키는 상위 폴더로 가는 동작이 되면 안 된다.
    while ratatui::crossterm::event::poll(Duration::ZERO).unwrap_or(false) {
        let _ = ratatui::crossterm::event::read();
    }
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen, Show);
        previous_hook(info);
    }));
    let _guard = TerminalGuard;

    let (action_tx, action_rx) = unbounded();
    let (update_tx, update_rx) = unbounded();
    let (command_tx, command_rx) = unbounded();
    let latest = Arc::new([AtomicU64::new(0), AtomicU64::new(0)]);
    let _event_thread = event::spawn(action_tx);
    let _io_thread = worker::spawn(command_rx, update_tx, Arc::clone(&latest));

    let (_, height) = size().context("터미널 크기를 읽지 못했습니다")?;
    app.set_screen(height);
    for panel in [0, 1] {
        let effect = app.request_scan(panel);
        dispatch(effect, &command_tx, &latest);
    }
    let _ = command_tx.send(IoRequest::LoadDisks { generation: 0 });
    let _ = app.take_pending_volumes();

    terminal.draw(|frame| ui::render(frame, &app))?;
    app.dirty.set(false);

    loop {
        let timeout = if app.typeahead.is_empty() {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(80)
        };
        crossbeam_channel::select! {
            recv(action_rx) -> message => {
                if let Ok(action) = message {
                    let effect = app.handle(action);
                    if apply_effect(
                        effect,
                        &mut terminal,
                        &mut app,
                        &action_rx,
                        &command_tx,
                        &latest,
                    )? {
                        break;
                    }
                }
            }
            recv(update_rx) -> message => {
                if let Ok(update) = message {
                    apply_update(&mut app, update, &command_tx, &latest);
                }
            }
            default(timeout) => {}
        }
        while let Ok(action) = action_rx.try_recv() {
            let effect = app.handle(action);
            if apply_effect(
                effect,
                &mut terminal,
                &mut app,
                &action_rx,
                &command_tx,
                &latest,
            )? {
                finish(&app, &command_tx, &latest);
                restore(&mut terminal)?;
                return Ok(());
            }
        }
        while let Ok(update) = update_rx.try_recv() {
            apply_update(&mut app, update, &command_tx, &latest);
        }
        app.expire_typeahead();
        if app.tick_clock() {
            app.dirty.set(true);
        }
        if app.dirty.get() {
            terminal.draw(|frame| ui::render(frame, &app))?;
            app.dirty.set(false);
        }
    }

    finish(&app, &command_tx, &latest);
    restore(&mut terminal)?;
    Ok(())
}

fn apply_update(
    app: &mut App,
    update: IoUpdate,
    command_tx: &crossbeam_channel::Sender<IoRequest>,
    latest: &Arc<[AtomicU64; 2]>,
) {
    app.apply_io(update);
    let panels = app.take_pending_scans();
    for panel in panels {
        let effect = app.request_scan(panel);
        dispatch(effect, command_tx, latest);
    }
    if app.take_pending_volumes() {
        let _ = command_tx.send(IoRequest::LoadDisks { generation: 0 });
    }
}

fn dispatch(
    effect: Effect,
    command_tx: &crossbeam_channel::Sender<IoRequest>,
    latest: &Arc<[AtomicU64; 2]>,
) -> bool {
    match effect {
        Effect::Quit => true,
        Effect::None => false,
        Effect::Scan {
            panel,
            path,
            generation,
        } => {
            latest[panel].store(generation, Ordering::Relaxed);
            let _ = command_tx.send(IoRequest::Scan {
                panel,
                path,
                generation,
            });
            false
        }
        Effect::LoadSystem { generation } => {
            let _ = command_tx.send(IoRequest::LoadSystem { generation });
            false
        }
        Effect::LoadDisks { generation } => {
            let _ = command_tx.send(IoRequest::LoadDisks { generation });
            false
        }
        Effect::Operate(job) => {
            let _ = command_tx.send(IoRequest::Operate(job));
            false
        }
        Effect::Edit { .. } => false,
        Effect::OpenView { path, generation } => {
            let _ = command_tx.send(IoRequest::OpenView { path, generation });
            false
        }
    }
}

fn apply_effect(
    effect: Effect,
    terminal: &mut Term,
    app: &mut App,
    action_rx: &crossbeam_channel::Receiver<crate::action::Action>,
    command_tx: &crossbeam_channel::Sender<IoRequest>,
    latest: &Arc<[AtomicU64; 2]>,
) -> anyhow::Result<bool> {
    match effect {
        Effect::Edit { path } => {
            run_editor(terminal, app, &path, action_rx)?;
            let panels = app.take_pending_scans();
            for panel in panels {
                let scan = app.request_scan(panel);
                dispatch(scan, command_tx, latest);
            }
            Ok(false)
        }
        other => Ok(dispatch(other, command_tx, latest)),
    }
}

fn run_editor(
    terminal: &mut Term,
    app: &mut App,
    path: &Path,
    action_rx: &crossbeam_channel::Receiver<crate::action::Action>,
) -> anyhow::Result<()> {
    event::pause_input();
    while action_rx.try_recv().is_ok() {}
    restore(terminal)?;
    let launched = Command::new(&app.editor)
        .arg(path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();
    let setup = setup_terminal();
    while ratatui::crossterm::event::poll(Duration::ZERO).unwrap_or(false) {
        let _ = ratatui::crossterm::event::read();
    }
    while action_rx.try_recv().is_ok() {}
    event::resume_input();
    *terminal = setup?;
    match launched {
        Ok(_) => {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            app.status = format!("{name} 편집을 마쳤습니다.");
        }
        Err(err) => {
            app.status = format!("{} 을(를) 실행하지 못했습니다: {err}", app.editor);
        }
    }
    app.refresh_both();
    Ok(())
}

fn finish(
    app: &App,
    command_tx: &crossbeam_channel::Sender<IoRequest>,
    latest: &Arc<[AtomicU64; 2]>,
) {
    latest[0].store(u64::MAX, Ordering::Relaxed);
    latest[1].store(u64::MAX, Ordering::Relaxed);
    let _ = config::write_lastdir(&app.panels[app.active].cwd);
    let _ = command_tx.send(IoRequest::Shutdown);
}

fn initial_paths() -> anyhow::Result<(PathBuf, PathBuf)> {
    let cwd = std::env::current_dir().context("현재 폴더를 읽지 못했습니다")?;
    let mut args = std::env::args_os().skip(1);
    let left = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| cwd.clone());
    let right = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| left.clone());
    Ok((fs::scan::absolutize(left), fs::scan::absolutize(right)))
}

type Term = Terminal<CrosstermBackend<BufWriter<Stdout>>>;

fn setup_terminal() -> anyhow::Result<Term> {
    // NO_COLOR가 있으면 crossterm이 색 코드를 지운다.
    // 검정 바탕과 시안 막대, 확장자 색이 이 프로그램의 화면이라 색을 다시 켠다.
    ratatui::crossterm::style::Colored::set_ansi_color_disabled(false);
    enable_raw_mode().context("터미널 입력을 준비하지 못했습니다")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, Hide, SetTitle("mdir-next"))
        .context("화면을 전환하지 못했습니다")?;
    let stdout = BufWriter::with_capacity(128 * 1024, stdout);
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    terminal.clear()?;
    Ok(terminal)
}

fn restore(terminal: &mut Term) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        Show,
        SetTitle("")
    )?;
    terminal.backend_mut().flush()?;
    Ok(())
}

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen, Show);
    }
}
