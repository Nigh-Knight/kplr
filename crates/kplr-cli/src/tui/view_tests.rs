use super::*;
use ratatui::{backend::TestBackend, Terminal};

fn fixture() -> App {
    let mut app = App::new(vec![
        ProviderRow {
            id: "local-a".into(),
            label: "Synthetic alpha".into(),
            domain: "sim-a".into(),
            kind: "dev".into(),
        },
        ProviderRow {
            id: "local-spare".into(),
            label: "Synthetic spare".into(),
            domain: "sim-spare".into(),
            kind: "dev".into(),
        },
    ]);
    app.model.revision = Some(7);
    app.model.files = vec![
        FileRow {
            id: "file-synthetic-001".into(),
            name: "Synthetic notes.txt".into(),
            size: 2048,
            health: "unknown".into(),
            policy: "Encrypted / Resilient".into(),
            providers: vec!["local-a".into()],
            verified: None,
        },
        FileRow {
            id: "file-synthetic-002".into(),
            name: "Synthetic image.bin".into(),
            size: 1_048_576,
            health: "verified".into(),
            policy: "Encrypted / Single".into(),
            providers: vec!["local-spare".into()],
            verified: Some(1000),
        },
    ];
    app.model.jobs = vec![JobRow {
        id: "job-synthetic-001".into(),
        file_id: "file-synthetic-001".into(),
        source: "local-a".into(),
        destination: "local-spare".into(),
        state: "failed".into(),
        due: 1200,
        attempts: 1,
        retire: false,
    }];
    app.model.logs = vec![LogRow {
        at: 1000,
        level: "info".into(),
        code: "upload_complete".into(),
        subject: Some("file-synthetic-001".into()),
    }];
    app.status = "Synthetic test fixture. No live providers contacted.".into();
    app.stale = false;
    app
}
fn key(app: &mut App, code: KeyCode) -> Option<Action> {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame, 3)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut lines = Vec::new();
    for y in 0..height {
        let mut line = String::new();
        for x in 0..width {
            line.push_str(buffer[(x, y)].symbol());
        }
        lines.push(line.trim_end().to_owned());
    }
    lines.join("\n")
}

#[test]
fn library_layout_and_semantic_status_snapshot() {
    let mut app = fixture();
    let screen = render(&mut app, 120, 30);
    assert!(
        screen.contains("1 Library") && screen.contains("2 Providers") && screen.contains("5 Logs")
    );
    assert!(screen.contains("Synthetic notes.txt"));
    assert!(screen.contains("UNKNOWN") && screen.contains("VERIFIED"));
    assert!(screen.contains("Details"));
    assert!(screen.contains("original files are never deleted"));
    assert!(!screen.contains("http://") && !screen.contains("secret_key"));
    // Stable textual snapshot of the title/filter rows; colors are checked separately.
    let top: Vec<_> = screen.lines().take(7).collect();
    assert_eq!(
        top[0],
        " KPLR  Library & recovery   catalog r7 · recorded evidence"
    );
    assert_eq!(
        top[1],
        " Explicit config · standard keys · original files are never deleted"
    );
    assert_eq!(top[5], " / Filter: all items");
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|frame| app.draw(frame, 0)).unwrap();
    assert_eq!(terminal.backend().buffer()[(1, 0)].fg, PURPLE);
    assert_eq!(terminal.backend().buffer()[(119, 29)].bg, Color::Black);
    if std::env::var_os("KPLR_WRITE_SYNTHETIC_SNAPSHOT").is_some() {
        std::fs::write(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tui-synthetic-snapshot.txt"),
            &screen,
        )
        .unwrap();
    }
}

#[test]
fn keyboard_search_and_relationship_navigation() {
    let mut app = fixture();
    key(&mut app, KeyCode::Char('/'));
    for ch in "image".chars() {
        key(&mut app, KeyCode::Char(ch));
    }
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.visible(), vec![1]);
    assert_eq!(
        key(&mut app, KeyCode::Char('v')),
        Some(Action::Verify("file-synthetic-002".into()))
    );
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('p'));
    assert_eq!(app.tab, 1);
    assert_eq!(app.visible(), vec![0]);
    assert!(render(&mut app, 100, 24).contains("[RELATED]"));
    key(&mut app, KeyCode::Char('f'));
    assert_eq!(app.tab, 0);
    assert_eq!(app.visible(), vec![0]);
    key(&mut app, KeyCode::Char('J'));
    assert_eq!(app.tab, 2);
    assert_eq!(app.visible(), vec![0]);
    assert_eq!(
        key(&mut app, KeyCode::Char('y')),
        Some(Action::Retry("job-synthetic-001".into()))
    );
    key(&mut app, KeyCode::Char('f'));
    assert_eq!(app.tab, 0);
    key(&mut app, KeyCode::Char('5'));
    key(&mut app, KeyCode::Char('f'));
    assert_eq!(app.tab, 0);
    assert_eq!(app.visible(), vec![0]);
}

#[test]
fn resize_narrow_details_help_and_empty_states() {
    let mut app = fixture();
    assert!(render(&mut app, 70, 24).contains("Synthetic notes.txt"));
    assert!(!render(&mut app, 70, 24).contains("Details"));
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 70, 24).contains("Details"));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('?'));
    assert!(render(&mut app, 100, 30).contains("Keyboard help"));
    key(&mut app, KeyCode::Esc);
    for (width, height) in [
        (0, 0),
        (1, 1),
        (20, 8),
        (47, 13),
        (48, 14),
        (80, 24),
        (120, 40),
        (180, 50),
    ] {
        let screen = render(&mut app, width, height);
        if width == 47 {
            assert!(screen.contains("Resize"));
        }
    }
    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Char('z'));
    key(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 100, 30).contains("No matching items"));
    assert_eq!(key(&mut app, KeyCode::Char('v')), None);
    render(&mut app, 30, 8);
    assert_eq!(
        key(&mut app, KeyCode::Char('b')),
        None,
        "hidden actions cannot run when too small"
    );
    assert_eq!(key(&mut app, KeyCode::Char('q')), Some(Action::Quit));
    render(&mut app, 48, 14);
    assert!(render(&mut app, 48, 14).contains("5 Logs"));
}

#[test]
fn prompts_require_explicit_input_and_busy_actions_do_not_overlap() {
    let mut app = fixture();
    key(&mut app, KeyCode::Char('r'));
    assert!(render(&mut app, 100, 30).contains("NEW output path"));
    assert_eq!(key(&mut app, KeyCode::Enter), None);
    for c in ".dev/recovered.bin".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert_eq!(
        key(&mut app, KeyCode::Enter),
        Some(Action::Recover {
            id: "file-synthetic-001".into(),
            path: ".dev/recovered.bin".into()
        })
    );
    key(&mut app, KeyCode::Char('R'));
    for c in "no".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert_eq!(key(&mut app, KeyCode::Enter), None);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('R'));
    for c in "RESTORE".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    assert_eq!(key(&mut app, KeyCode::Enter), Some(Action::Restore));
    app.busy = Some("Verifying".into());
    assert_eq!(key(&mut app, KeyCode::Char('g')), None);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.tab, 1, "navigation remains active while busy");
    assert!(render(&mut app, 120, 30).contains("3s / 120s deadline"));
    assert_eq!(key(&mut app, KeyCode::Char('q')), Some(Action::Quit));
}

#[test]
fn shrinking_dataset_clamps_selection_and_filters_never_panic() {
    let mut app = fixture();
    key(&mut app, KeyCode::End);
    assert_eq!(app.selected, 1);
    app.model.files.clear();
    assert!(render(&mut app, 100, 30).contains("Your library is empty"));
    assert_eq!(app.selected, 0);
    for n in '1'..='5' {
        key(&mut app, KeyCode::Char(n));
        for _ in 0..30 {
            key(&mut app, KeyCode::Down);
        }
        render(&mut app, 48, 14);
    }
}
