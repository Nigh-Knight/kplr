mod view;

use crate::{bounded, file_error, local_files, recover, AppResult};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, Event, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
        PushKeyboardEnhancementFlags,
    },
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use kplr_core::{Catalog, Engine};
use kplr_transport::ConnectionConfig;
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{
    future::Future,
    io::{self, IsTerminal},
    pin::Pin,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use view::{Action, App, FileRow, JobRow, LogRow, Model, ProviderRow};

type Screen = Terminal<CrosstermBackend<io::Stdout>>;
type Work<'a> = Pin<Box<dyn Future<Output = AppResult<Completion>> + 'a>>;
struct Completion {
    message: String,
    catalog: Option<Catalog>,
}

/// Drop restores terminal state on normal exit, errors and unwinding.
struct TerminalGuard {
    raw: bool,
    alternate: bool,
    enhanced: bool,
}
impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        let mut guard = Self {
            raw: false,
            alternate: false,
            enhanced: false,
        };
        terminal::enable_raw_mode()?;
        guard.raw = true;
        guard.alternate = true;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.enhanced {
            let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
        }
        if self.alternate {
            let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
        }
        if self.raw {
            let _ = terminal::disable_raw_mode();
        }
    }
}

/// Run crossterm's real protocol query in a bounded helper. Some terminals reply
/// to the Kitty query but omit device attributes, which can block its parser.
/// A process boundary permits a deadline without abandoning a thread holding tty IO.
fn detect_keyboard() -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut child) = Command::new(executable)
        .env("_KPLR_KEYBOARD_PROBE", "1")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < Duration::from_millis(2500) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

pub fn keyboard_probe_requested() -> bool {
    std::env::var_os("_KPLR_KEYBOARD_PROBE").as_deref() == Some(std::ffi::OsStr::new("1"))
}
pub fn keyboard_probe() -> bool {
    terminal::supports_keyboard_enhancement().unwrap_or(false)
}

pub async fn run(engine: Engine, config: &ConnectionConfig) -> AppResult<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("The TUI needs an interactive terminal on stdin/stdout. Use list, health or jobs in pipelines.".into());
    }
    let providers = config
        .providers
        .iter()
        .map(|p| ProviderRow {
            id: local_files::text(&p.id),
            label: local_files::text(&p.label),
            domain: local_files::text(&p.failure_domain),
            kind: local_files::text(&p.kind),
        })
        .collect();
    let mut app = App::new(providers);
    let mut guard = TerminalGuard::enter().map_err(|e| file_error("Enter terminal", e))?;
    let mut screen = Terminal::new(CrosstermBackend::new(io::stdout()))
        .map_err(|e| file_error("Create terminal screen", e))?;
    app.status =
        "Detecting keyboard enhancement (2.5s deadline; standard keys always supported)...".into();
    screen
        .draw(|frame| app.draw(frame, 0))
        .map_err(|e| file_error("Draw terminal", e))?;
    let enhanced = detect_keyboard();
    // The helper may have been killed while restoring raw mode; reassert our mode.
    terminal::enable_raw_mode().map_err(|e| file_error("Restore terminal input mode", e))?;
    if enhanced {
        guard.enhanced = true;
        if execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )
        .is_ok()
        {
            app.keyboard = "Kitty enhanced keys".into();
        }
    }
    let (send, mut receive) = tokio::sync::mpsc::channel(64);
    let stop = Arc::new(AtomicBool::new(false));
    let reader_stop = stop.clone();
    let reader = std::thread::spawn(move || {
        while !reader_stop.load(Ordering::Relaxed) {
            let next = match event::poll(Duration::from_millis(80)) {
                Ok(false) => continue,
                Ok(true) => event::read(),
                Err(error) => Err(error),
            };
            let failed = next.is_err();
            if send.blocking_send(next).is_err() || failed {
                break;
            }
        }
    });
    let result = event_loop(&mut screen, &mut app, &engine, &mut receive).await;
    stop.store(true, Ordering::Relaxed);
    drop(receive); // Unblocks a reader with a full event queue before join.
    let _ = reader.join();
    drop(screen);
    drop(guard);
    result
}

async fn event_loop(
    screen: &mut Screen,
    app: &mut App,
    engine: &Engine,
    events: &mut tokio::sync::mpsc::Receiver<io::Result<Event>>,
) -> AppResult<()> {
    let mut work: Option<Work<'_>> = Some(operation(engine, Action::Refresh));
    let mut started = Instant::now();
    app.busy = Some("Refreshing catalog".into());
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    loop {
        screen
            .draw(|frame| app.draw(frame, started.elapsed().as_secs()))
            .map_err(|e| file_error("Draw terminal", e))?;
        tokio::select! {
            result = async { work.as_mut().expect("guarded future").await }, if work.is_some() => {
                work = None;
                app.busy = None;
                match result {
                    Ok(result) => {
                        if let Some(catalog) = result.catalog {
                            app.model = model(catalog, std::mem::take(&mut app.model.providers));
                            app.stale = false;
                        }
                        app.status = result.message;
                    }
                    Err(error) => { app.stale = true; app.status = error; }
                }
            }
            event = events.recv() => match event {
                Some(Ok(Event::Key(key))) if key.kind != KeyEventKind::Release => {
                    if let Some(action) = app.key(key) {
                        if action == Action::Quit {
                            if work.is_some() { return Err("Exited during an operation. Completion is unknown; inspect catalog/jobs before retrying.".into()); }
                            return Ok(());
                        }
                        if work.is_none() {
                            app.busy = Some(action_label(&action).into());
                            started = Instant::now();
                            work = Some(operation(engine, action));
                        }
                    }
                }
                Some(Ok(_)) => {},
                Some(Err(error)) => return Err(file_error("Read terminal input", error)),
                None => return Err("Terminal input closed.".into()),
            },
            _ = tick.tick() => {}
        }
    }
}
fn action_label(action: &Action) -> &'static str {
    match action {
        Action::Refresh => "Refreshing catalog",
        Action::Verify(_) => "Reading / reconstructing / hashing",
        Action::Recover { .. } => "Recovering to new output",
        Action::Rotate { .. } => "Recording safe rotation",
        Action::Rename { .. } => "Renaming metadata",
        Action::Retry(_) => "Recording explicit retry",
        Action::Run => "Advancing one durable job pass",
        Action::Backup => "Saving encrypted catalog copy",
        Action::Restore => "Authenticating catalog recovery",
        Action::Quit => "Exiting",
    }
}
fn operation(engine: &Engine, action: Action) -> Work<'_> {
    Box::pin(async move {
        // The outer deadline also bounds mutation + refresh together, not just each request.
        tokio::time::timeout(Duration::from_secs(120), async move {
            let message = match action {
                Action::Refresh => "Catalog refreshed. Evidence is recorded, not live health.".into(),
                Action::Verify(id) => {
                    let result = bounded(engine.verify(&id)).await?;
                    format!("Verification recorded: recoverable={} · {}/{} pieces available.", result.recoverable, result.available, result.expected)
                }
                Action::Recover { id, path } => { recover(engine, &id, std::path::Path::new(&path)).await?; "Exact bytes saved to a NEW private output; original retained.".into() }
                Action::Rotate { id, provider } => {
                    bounded(engine.schedule_rotation(&id, &provider, kplr_core::now_ms(), false)).await?;
                    "Safe rotation scheduled with source retained. g advances one pass; no background executor.".into()
                }
                Action::Rename { id, name } => { bounded(engine.rename(&id, name)).await?; "Display name updated; content unchanged.".into() }
                Action::Retry(id) => { bounded(engine.retry_job(&id)).await?; "Explicit retry recorded. Press g to advance one pass.".into() }
                Action::Run => { let count = bounded(engine.run_jobs(kplr_core::now_ms())).await?; format!("Foreground pass finished: {count} jobs advanced. Run again for the next step.") }
                Action::Backup => { bounded(engine.backup_catalog()).await?; "Encrypted recovery catalog copied. Save config/key independently.".into() }
                Action::Restore => { bounded(engine.restore_catalog()).await?; "Authenticated catalog restored. Verify file recovery next.".into() }
                Action::Quit => return Err("Operation cancelled.".into()),
            };
            // Action success is not reported as failure if only the refresh fails.
            match bounded(engine.snapshot()).await {
                Ok(catalog) => Ok(Completion { message, catalog: Some(catalog) }),
                Err(error) => Err(format!("{message} Refresh failed: {error}")),
            }
        }).await.map_err(|_| "Operation exceeded 120s. Completion is unknown; refresh before retrying. Reserved output may be empty or partial.".to_owned())?
    })
}
fn model(catalog: Catalog, providers: Vec<ProviderRow>) -> Model {
    Model {
        files: catalog
            .files
            .into_iter()
            .map(|f| {
                let providers = f
                    .provider_ids()
                    .iter()
                    .map(|p| local_files::text(p))
                    .collect();
                FileRow {
                    id: local_files::text(&f.id),
                    name: local_files::text(&f.name),
                    size: f.size,
                    health: local_files::text(&f.health),
                    policy: format!("{:?} / {:?}", f.policy.confidentiality, f.policy.redundancy),
                    providers,
                    verified: f.verified_at_ms,
                }
            })
            .collect(),
        providers,
        jobs: catalog
            .jobs
            .into_iter()
            .map(|j| JobRow {
                id: local_files::text(&j.id),
                file_id: local_files::text(&j.file_id),
                source: local_files::text(&j.source),
                destination: local_files::text(&j.destination),
                state: format!("{:?}", j.state).to_lowercase(),
                due: j.not_before_ms,
                attempts: j.attempts,
                retire: j.retire_source,
            })
            .collect(),
        logs: catalog
            .events
            .into_iter()
            .rev()
            .map(|e| LogRow {
                at: e.at_ms,
                level: local_files::text(&e.level),
                code: local_files::text(&e.code),
                subject: e.subject.map(|s| local_files::text(&s)),
            })
            .collect(),
        revision: Some(catalog.revision),
        recovery_at: catalog.recovery_copy_at_ms,
        loaded_at: Some(kplr_core::now_ms()),
    }
}
