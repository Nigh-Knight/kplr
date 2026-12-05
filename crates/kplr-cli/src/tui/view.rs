use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap},
    Frame,
};

const INK: Color = Color::Rgb(229, 231, 239);
const MUTED: Color = Color::Rgb(160, 165, 184);
const PURPLE: Color = Color::Rgb(179, 157, 255);
const TEAL: Color = Color::Rgb(111, 224, 199);
const AMBER: Color = Color::Rgb(245, 196, 113);
const PANEL: Color = Color::Rgb(14, 14, 21);
const SELECTED: Color = Color::Rgb(43, 32, 69);
const TABS: [&str; 5] = ["Library", "Providers", "Jobs", "Health", "Logs"];

#[derive(Clone, Default)]
pub struct FileRow {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub health: String,
    pub policy: String,
    pub providers: Vec<String>,
    pub verified: Option<u64>,
}
#[derive(Clone, Default)]
pub struct ProviderRow {
    pub id: String,
    pub label: String,
    pub domain: String,
    pub kind: String,
}
#[derive(Clone, Default)]
pub struct JobRow {
    pub id: String,
    pub file_id: String,
    pub source: String,
    pub destination: String,
    pub state: String,
    pub due: u64,
    pub attempts: u32,
    pub retire: bool,
}
#[derive(Clone, Default)]
pub struct LogRow {
    pub at: u64,
    pub level: String,
    pub code: String,
    pub subject: Option<String>,
}
#[derive(Default)]
pub struct Model {
    pub files: Vec<FileRow>,
    pub providers: Vec<ProviderRow>,
    pub jobs: Vec<JobRow>,
    pub logs: Vec<LogRow>,
    pub revision: Option<u64>,
    pub recovery_at: Option<u64>,
    pub loaded_at: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Verify(String),
    Recover { id: String, path: String },
    Rotate { id: String, provider: String },
    Rename { id: String, name: String },
    Retry(String),
    Run,
    Backup,
    Restore,
    Quit,
}
#[derive(Clone)]
enum PromptKind {
    Recover(String),
    Rotate(String),
    Rename(String),
    Restore,
}
struct Prompt {
    kind: PromptKind,
    input: String,
}

pub struct App {
    pub model: Model,
    pub tab: usize,
    pub selected: usize,
    pub query: String,
    pub searching: bool,
    pub help: bool,
    pub details: bool,
    status_open: bool,
    overlay_scroll: u16,
    cramped: bool,
    pub status: String,
    pub stale: bool,
    pub keyboard: String,
    pub busy: Option<String>,
    prompt: Option<Prompt>,
    file_filter: Option<String>,
    provider_filter: Vec<String>,
}
impl App {
    pub fn new(providers: Vec<ProviderRow>) -> Self {
        Self {
            model: Model {
                providers,
                ..Model::default()
            },
            tab: 0,
            selected: 0,
            query: String::new(),
            searching: false,
            help: false,
            details: false,
            status_open: false,
            overlay_scroll: 0,
            cramped: false,
            status: "Connecting to the explicit configuration...".into(),
            stale: true,
            keyboard: "standard keys".into(),
            busy: None,
            prompt: None,
            file_filter: None,
            provider_filter: Vec::new(),
        }
    }
    fn visible(&self) -> Vec<usize> {
        let query = self.query.to_lowercase();
        match self.tab {
            0 | 3 => self
                .model
                .files
                .iter()
                .enumerate()
                .filter(|(_, f)| {
                    (self.file_filter.as_ref().is_none_or(|id| id == &f.id))
                        && (self.provider_filter.is_empty()
                            || f.providers.iter().any(|p| self.provider_filter.contains(p)))
                        && format!("{} {} {}", f.name, f.id, f.health)
                            .to_lowercase()
                            .contains(&query)
                })
                .map(|(i, _)| i)
                .collect(),
            1 => self
                .model
                .providers
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    (self.provider_filter.is_empty() || self.provider_filter.contains(&p.id))
                        && format!("{} {} {} {}", p.id, p.label, p.domain, p.kind)
                            .to_lowercase()
                            .contains(&query)
                })
                .map(|(i, _)| i)
                .collect(),
            2 => self
                .model
                .jobs
                .iter()
                .enumerate()
                .filter(|(_, j)| {
                    self.file_filter.as_ref().is_none_or(|id| id == &j.file_id)
                        && format!(
                            "{} {} {} {} {}",
                            j.id, j.file_id, j.state, j.source, j.destination
                        )
                        .to_lowercase()
                        .contains(&query)
                })
                .map(|(i, _)| i)
                .collect(),
            _ => self
                .model
                .logs
                .iter()
                .enumerate()
                .filter(|(_, event)| {
                    format!(
                        "{} {} {}",
                        event.level,
                        event.code,
                        event.subject.as_deref().unwrap_or("")
                    )
                    .to_lowercase()
                    .contains(&query)
                })
                .map(|(i, _)| i)
                .collect(),
        }
    }
    fn selected_index(&self) -> Option<usize> {
        let rows = self.visible();
        rows.get(self.selected.min(rows.len().saturating_sub(1)))
            .copied()
    }
    fn selected_file(&self) -> Option<&FileRow> {
        if matches!(self.tab, 0 | 3) {
            self.selected_index().and_then(|i| self.model.files.get(i))
        } else {
            None
        }
    }
    fn change_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.selected = 0;
        self.details = false;
        self.query.clear();
        self.file_filter = None;
        self.provider_filter.clear();
    }
    pub fn key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }
        if self.cramped {
            return if key.code == KeyCode::Char('q') {
                Some(Action::Quit)
            } else {
                None
            };
        }
        if let Some(prompt) = &mut self.prompt {
            match key.code {
                KeyCode::Esc => self.prompt = None,
                KeyCode::Backspace => {
                    prompt.input.pop();
                }
                KeyCode::Char(c) if !c.is_control() && prompt.input.len() < 4096 => {
                    prompt.input.push(c)
                }
                KeyCode::Enter => {
                    let input = prompt.input.clone();
                    if input.trim().is_empty() {
                        self.status = "Enter a value, or Esc to cancel.".into();
                        return None;
                    }
                    let action = match &prompt.kind {
                        PromptKind::Recover(id) => Action::Recover {
                            id: id.clone(),
                            path: input,
                        },
                        PromptKind::Rotate(id) => Action::Rotate {
                            id: id.clone(),
                            provider: input.trim().into(),
                        },
                        PromptKind::Rename(id) => Action::Rename {
                            id: id.clone(),
                            name: input,
                        },
                        PromptKind::Restore if input == "RESTORE" => Action::Restore,
                        PromptKind::Restore => {
                            self.status = "Type RESTORE exactly, or Esc to cancel.".into();
                            return None;
                        }
                    };
                    self.prompt = None;
                    return Some(action);
                }
                _ => {}
            }
            return None;
        }
        if self.help || self.status_open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('!') => {
                    self.help = false;
                    self.status_open = false;
                    self.overlay_scroll = 0;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.overlay_scroll = self.overlay_scroll.saturating_add(1).min(22)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.overlay_scroll = self.overlay_scroll.saturating_sub(1)
                }
                KeyCode::Char('q') => return Some(Action::Quit),
                _ => {}
            }
            return None;
        }
        if self.searching {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.searching = false,
                KeyCode::Backspace => {
                    self.query.pop();
                    self.selected = 0;
                }
                KeyCode::Char(c) if !c.is_control() && self.query.len() < 240 => {
                    self.query.push(c);
                    self.selected = 0;
                }
                _ => {}
            }
            return None;
        }
        match key.code {
            KeyCode::Char('q') => return Some(Action::Quit),
            KeyCode::Char('?') => {
                self.help = true;
                self.overlay_scroll = 0;
            }
            KeyCode::Char('!') => {
                self.status_open = true;
                self.overlay_scroll = 0;
            }
            KeyCode::Tab => self.change_tab((self.tab + 1) % 5),
            KeyCode::BackTab => self.change_tab((self.tab + 4) % 5),
            KeyCode::Char(n @ '1'..='5') => self.change_tab(n as usize - '1' as usize),
            KeyCode::Char('/') => self.searching = true,
            KeyCode::Esc => {
                if self.details {
                    self.details = false;
                } else {
                    self.query.clear();
                    self.file_filter = None;
                    self.provider_filter.clear();
                    self.selected = 0;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(self.visible().len().saturating_sub(1))
            }
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.visible().len().saturating_sub(1),
            KeyCode::Enter => self.details = !self.details,
            KeyCode::Char('p') => {
                if let Some(file) = self.selected_file() {
                    let providers = file.providers.clone();
                    self.change_tab(1);
                    self.provider_filter = providers;
                }
            }
            KeyCode::Char('J') => {
                if let Some(file) = self.selected_file() {
                    let id = file.id.clone();
                    self.change_tab(2);
                    self.file_filter = Some(id);
                }
            }
            KeyCode::Char('f') => match self.tab {
                1 => {
                    if let Some(i) = self.selected_index() {
                        let id = self.model.providers[i].id.clone();
                        self.change_tab(0);
                        self.provider_filter = vec![id];
                    }
                }
                2 => {
                    if let Some(i) = self.selected_index() {
                        let id = self.model.jobs[i].file_id.clone();
                        self.change_tab(0);
                        self.file_filter = Some(id);
                    }
                }
                4 => {
                    if let Some(i) = self.selected_index() {
                        if let Some(id) = self.model.logs[i].subject.clone() {
                            if self.model.files.iter().any(|f| f.id == id) {
                                self.change_tab(0);
                                self.file_filter = Some(id);
                            } else if let Some(file_id) = self
                                .model
                                .jobs
                                .iter()
                                .find(|j| j.id == id)
                                .map(|j| j.file_id.clone())
                            {
                                self.change_tab(2);
                                self.file_filter = Some(file_id);
                            } else {
                                self.status =
                                    "Event subject is not in the current library or job list."
                                        .into();
                            }
                        }
                    }
                }
                _ => {}
            },
            KeyCode::Char(c)
                if matches!(c, 'v' | 'r' | 'o' | 'n' | 'y' | 'g' | 'b' | 'R' | 'u') =>
            {
                if self.busy.is_some() {
                    self.status =
                        "An operation is running; wait for its result before starting another."
                            .into();
                    return None;
                }
                match c {
                    'u' => return Some(Action::Refresh),
                    'g' => return Some(Action::Run),
                    'b' => return Some(Action::Backup),
                    'R' => {
                        self.prompt = Some(Prompt {
                            kind: PromptKind::Restore,
                            input: String::new(),
                        })
                    }
                    'y' if self.tab == 2 => {
                        if let Some(i) = self.selected_index() {
                            return Some(Action::Retry(self.model.jobs[i].id.clone()));
                        }
                    }
                    'v' | 'r' | 'o' | 'n' => {
                        if let Some(file) = self.selected_file() {
                            let id = file.id.clone();
                            if c == 'v' {
                                return Some(Action::Verify(id));
                            }
                            let kind = match c {
                                'r' => PromptKind::Recover(id),
                                'o' => PromptKind::Rotate(id),
                                _ => PromptKind::Rename(id),
                            };
                            self.prompt = Some(Prompt {
                                kind,
                                input: String::new(),
                            });
                        } else {
                            self.status = "Select a file in Library or Health first.".into();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }
    pub fn draw(&mut self, frame: &mut Frame, elapsed_seconds: u64) {
        let area = frame.area();
        frame.render_widget(
            Block::default().style(Style::default().bg(Color::Black).fg(INK)),
            area,
        );
        self.cramped = area.width < 48 || area.height < 14;
        if self.cramped {
            let text = format!("KPLR\nResize to at least 48 columns × 14 rows.\nActions paused until resize.\n{}\nq / Ctrl+C quit", self.busy.as_ref().map(|task| format!("{task}: {elapsed_seconds}s / 120s deadline")).unwrap_or_else(|| "No operation in progress.".into()));
            frame.render_widget(
                Paragraph::new(text)
                    .style(Style::default().fg(AMBER))
                    .wrap(Wrap { trim: false }),
                area,
            );
            return;
        }
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Length(3),
                Constraint::Length(2),
                Constraint::Min(3),
                Constraint::Length(3),
            ])
            .split(area);
        let catalog_status = if self.stale {
            "STALE / not refreshed".into()
        } else {
            format!(
                "catalog r{} · recorded evidence",
                self.model.revision.unwrap_or(0)
            )
        };
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    Span::styled(
                        " KPLR ",
                        Style::default().fg(PURPLE).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" Library & recovery"),
                    Span::styled(
                        format!("   {catalog_status}"),
                        Style::default().fg(if self.stale { AMBER } else { MUTED }),
                    ),
                ]),
                Line::from(Span::styled(
                    format!(
                        " Explicit config · {} · original files are never deleted",
                        self.keyboard
                    ),
                    Style::default().fg(MUTED),
                )),
            ]),
            rows[0],
        );
        let tab_names = if area.width < 80 {
            ["Lib", "Prov", "Jobs", "Health", "Logs"]
        } else {
            TABS
        };
        frame.render_widget(
            Tabs::new(
                tab_names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| format!("{} {name}", i + 1)),
            )
            .padding("", " ")
            .select(self.tab)
            .highlight_style(
                Style::default()
                    .fg(PURPLE)
                    .bg(SELECTED)
                    .add_modifier(Modifier::BOLD),
            )
            .block(
                Block::default()
                    .borders(Borders::BOTTOM)
                    .border_style(Style::default().fg(SELECTED)),
            ),
            rows[1],
        );
        let linked = self.file_filter.is_some() || !self.provider_filter.is_empty();
        let query = if self.query.is_empty() {
            "all items"
        } else {
            &self.query
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    if self.searching {
                        " / EDIT FILTER > "
                    } else {
                        " / Filter: "
                    },
                    Style::default().fg(if self.searching { TEAL } else { MUTED }),
                ),
                Span::raw(query),
                Span::styled(
                    if linked {
                        "   [RELATED] Esc clears"
                    } else {
                        ""
                    },
                    Style::default().fg(AMBER),
                ),
            ])),
            rows[2],
        );
        let visible = self.visible();
        self.selected = self.selected.min(visible.len().saturating_sub(1));
        if area.width >= 90 {
            let panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
                .split(rows[3]);
            self.draw_list(frame, panes[0], &visible);
            self.draw_detail(frame, panes[1]);
        } else if self.details {
            self.draw_detail(frame, rows[3]);
        } else {
            self.draw_list(frame, rows[3], &visible);
        }
        let status = match &self.busy {
            Some(task) => format!(
                " {} {task} · {elapsed_seconds}s / 120s deadline · navigation remains available",
                ["|", "/", "-", "\\"][elapsed_seconds as usize % 4]
            ),
            None => format!(" ! Status: {}", self.status),
        };
        let shortcuts = match self.tab {
            0 | 3 => " v verify  r recover  o rotate  p providers  J jobs  ? help  q quit",
            1 => " f files on provider  / filter  u refresh  ? help  q quit",
            2 => " y retry  g run one pass  f related file  ? help  q quit",
            _ => " f follow subject  u refresh  ? help  q quit",
        };
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    status,
                    Style::default().fg(if self.stale { AMBER } else { TEAL }),
                )),
                Line::from(Span::styled(shortcuts, Style::default().fg(MUTED))),
            ])
            .block(
                Block::default()
                    .borders(Borders::TOP)
                    .border_style(Style::default().fg(SELECTED)),
            ),
            rows[4],
        );
        if self.help {
            self.draw_help(frame);
        }
        if self.status_open {
            let area = overlay(frame.area(), 82, 15);
            frame.render_widget(Clear, area);
            frame.render_widget(
                Paragraph::new(format!(
                    "{}\n\nLast successful refresh: {}\n\nUp/Down scroll · Esc close",
                    self.status,
                    evidence(self.model.loaded_at)
                ))
                .scroll((self.overlay_scroll, 0))
                .wrap(Wrap { trim: false })
                .style(
                    Style::default()
                        .bg(PANEL)
                        .fg(if self.stale { AMBER } else { TEAL }),
                )
                .block(
                    Block::default()
                        .title(" Full status / operation result ")
                        .borders(Borders::ALL),
                ),
                area,
            );
        }
        if self.prompt.is_some() {
            self.draw_prompt(frame);
        }
    }
    fn draw_list(&self, frame: &mut Frame, area: Rect, visible: &[usize]) {
        let title = format!(
            " {} · {} {} ",
            TABS[self.tab],
            visible.len(),
            if self.tab == 3 {
                "files / recorded only"
            } else {
                "items"
            }
        );
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(SELECTED))
            .style(Style::default().bg(PANEL));
        if visible.is_empty() {
            let text = if self.model.revision.is_none() {
                "No catalog loaded.\nPress u to refresh. R restores only an absent primary.\nCheck the status below; existing data is never overwritten."
            } else if !self.query.is_empty()
                || self.file_filter.is_some()
                || !self.provider_filter.is_empty()
            {
                "No matching items.\nEsc clears search and relationship filters."
            } else {
                match self.tab { 0 | 3 => "Your library is empty.\nUpload a synthetic file with the CLI:\nkplr --config PATH upload FILE\nKeep the original, then verify recovery.", 1 => "No providers configured.", 2 => "No rotation jobs.\nSelect a library file and press o to schedule a safe copy.\nJobs run only while a foreground executor is open.", _ => "No recorded events.\nEvents contain IDs and codes, never file contents." }
            };
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }).block(block),
                area,
            );
            return;
        }
        let items: Vec<ListItem> = visible
            .iter()
            .map(|i| match self.tab {
                0 => {
                    let file = &self.model.files[*i];
                    ListItem::new(vec![
                        Line::from(format!("[file] {}", file.name)),
                        Line::from(Span::styled(
                            format!(
                                "       {} · {} · {}",
                                size(file.size),
                                file.health.to_uppercase(),
                                short(&file.id)
                            ),
                            Style::default().fg(evidence_color(&file.health)),
                        )),
                    ])
                }
                1 => {
                    let p = &self.model.providers[*i];
                    ListItem::new(vec![
                        Line::from(format!("[store] {}", p.label)),
                        Line::from(Span::styled(
                            format!("        {} · {} · not probed", p.id, p.kind),
                            Style::default().fg(AMBER),
                        )),
                    ])
                }
                2 => {
                    let j = &self.model.jobs[*i];
                    ListItem::new(vec![
                        Line::from(format!(
                            "[job] {} · {}",
                            short(&j.id),
                            j.state.to_uppercase()
                        )),
                        Line::from(Span::styled(
                            format!(
                                "      {} -> {} · {} attempts",
                                j.source, j.destination, j.attempts
                            ),
                            Style::default().fg(if j.state == "complete" { TEAL } else { AMBER }),
                        )),
                    ])
                }
                3 => {
                    let f = &self.model.files[*i];
                    ListItem::new(vec![
                        Line::from(format!("{} · {}", f.health.to_uppercase(), f.name)),
                        Line::from(Span::styled(
                            format!("Checked: {}", evidence(f.verified)),
                            Style::default().fg(evidence_color(&f.health)),
                        )),
                    ])
                }
                _ => {
                    let e = &self.model.logs[*i];
                    ListItem::new(vec![
                        Line::from(format!("{} · {}", e.level.to_uppercase(), e.code)),
                        Line::from(Span::styled(
                            format!(
                                "at {} · subject {}",
                                e.at,
                                e.subject.as_deref().map(short).unwrap_or("none")
                            ),
                            Style::default().fg(MUTED),
                        )),
                    ])
                }
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(
            List::new(items)
                .block(block)
                .highlight_symbol("> ")
                .highlight_style(Style::default().bg(SELECTED).fg(INK)),
            area,
            &mut state,
        );
    }
    fn draw_detail(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(" Details · Enter toggles / Esc back ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(PURPLE))
            .style(Style::default().bg(PANEL));
        let mut lines = Vec::<Line>::new();
        if let Some(i) = self.selected_index() {
            match self.tab {
                0 | 3 => {
                    let f = &self.model.files[i];
                    lines.extend([Line::styled(f.name.clone(), Style::default().fg(INK).add_modifier(Modifier::BOLD)), Line::raw(format!("ID {}", f.id)), Line::raw(""),
                        Line::raw(format!("Size       {}", size(f.size))), Line::raw(format!("Policy     {}", f.policy)),
                        Line::styled(format!("Evidence   {} (recorded)", f.health.to_uppercase()), Style::default().fg(evidence_color(&f.health))),
                        Line::raw(format!("Checked    {}", evidence(f.verified))), Line::raw(format!("Providers  {}", f.providers.join(", "))), Line::raw(""),
                        Line::styled("v Verify now    r Recover exact bytes", Style::default().fg(TEAL)), Line::raw("o Rotate safely  n Rename metadata"), Line::raw("p Providers      J Related jobs"), Line::raw(""),
                        Line::styled("Past evidence can become stale. Upload success is not permission to delete originals.", Style::default().fg(AMBER))]);
                    if self.tab == 3 {
                        lines.push(Line::raw(format!(
                            "Catalog recovery copy: {}",
                            evidence(self.model.recovery_at)
                        )));
                        lines.push(Line::raw("b Save catalog copy · R Restore absent primary"));
                    }
                }
                1 => {
                    let p = &self.model.providers[i];
                    let files = self
                        .model
                        .files
                        .iter()
                        .filter(|f| f.providers.contains(&p.id))
                        .count();
                    lines.extend([Line::styled(p.label.clone(), Style::default().fg(INK).add_modifier(Modifier::BOLD)), Line::raw(format!("ID       {}", p.id)), Line::raw(format!("Protocol {}", p.kind)), Line::raw(format!("Domain   {}", p.domain)), Line::raw(format!("Files    {files}")), Line::raw(""),
                        Line::styled("Health: UNKNOWN / no live probe", Style::default().fg(AMBER)), Line::raw(if p.kind == "dev" { "Development domains are simulated folders, not independent durability." } else { "Configured does not mean authenticated or verified. Live operations need explicit approval." }),
                        Line::raw(""), Line::styled("f Browse files on this provider", Style::default().fg(TEAL)), Line::raw("Credentials and endpoints are not displayed.")]);
                }
                2 => {
                    let j = &self.model.jobs[i];
                    lines.extend([Line::raw(format!("Job {}", j.id)), Line::raw(format!("File {}", j.file_id)), Line::styled(format!("State {}", j.state.to_uppercase()), Style::default().fg(if j.state == "complete" { TEAL } else { AMBER })),
                        Line::raw(format!("{} -> {}", j.source, j.destination)), Line::raw(format!("Not before {} ms", j.due)), Line::raw(format!("Attempts {}", j.attempts)), Line::raw(format!("Retire source {}", j.retire)), Line::raw(""),
                        Line::raw("Copy -> verify -> publish -> optional retirement"), Line::raw("Failed work needs explicit retry. No always-on executor is configured."), Line::raw(""), Line::styled("y Retry · g Run one pass · f Related file", Style::default().fg(TEAL))]);
                }
                _ => {
                    let e = &self.model.logs[i];
                    lines.extend([Line::raw(format!("{} · {}", e.level.to_uppercase(), e.code)), Line::raw(format!("Recorded {} ms", e.at)), Line::raw(format!("Subject {}", e.subject.as_deref().unwrap_or("none"))), Line::raw(""), Line::raw("Bounded redacted event history. No content, credentials, endpoints or raw provider errors."), Line::styled("f Follow subject to file or job", Style::default().fg(TEAL))]);
                }
            }
        } else {
            lines.extend([Line::raw("Select a row to inspect its metadata."), Line::raw(""), Line::raw(format!("Recovery catalog copy: {}", evidence(self.model.recovery_at))), Line::raw("b Save encrypted catalog copy"), Line::raw("R Restore only an absent primary"), Line::raw(""), Line::styled("Keep the private config/key independently. Local simulated providers are not backups.", Style::default().fg(AMBER))]);
        }
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block),
            area,
        );
    }
    fn draw_help(&self, frame: &mut Frame) {
        let area = overlay(frame.area(), 78, 23);
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(
                    "Navigate",
                    Style::default().fg(PURPLE).add_modifier(Modifier::BOLD),
                ),
                Line::raw("Tab / Shift+Tab or 1-5 sections · Up/Down or j/k rows"),
                Line::raw("/ search · Enter details · Esc back/clear · q / Ctrl+C quit"),
                Line::raw("p file providers · J file jobs · f related files/event subject"),
                Line::raw(""),
                Line::styled(
                    "Act on selected file",
                    Style::default().fg(TEAL).add_modifier(Modifier::BOLD),
                ),
                Line::raw("v verify read/reconstruct/hash · r recover to NEW output"),
                Line::raw("o rotate to independent spare (source retained) · n rename"),
                Line::raw(""),
                Line::styled(
                    "Durable work & recovery",
                    Style::default().fg(TEAL).add_modifier(Modifier::BOLD),
                ),
                Line::raw("y retry selected job · g advance one pass · u refresh"),
                Line::raw("b save encrypted catalog copy · R restore absent primary"),
                Line::raw(""),
                Line::styled(
                    "Safety",
                    Style::default().fg(AMBER).add_modifier(Modifier::BOLD),
                ),
                Line::raw("Evidence is recorded, not a promise of present availability."),
                Line::raw("No content previews, deletion or automatic background runner."),
                Line::raw("Timeout/exit during a write: inspect state before retrying."),
                Line::raw("At narrow widths, Enter switches between list and details."),
                Line::raw(""),
                Line::raw("! full status · Up/Down scroll · ? / Esc close help."),
                Line::raw("Upload and diagnostics use the CLI."),
            ])
            .scroll((self.overlay_scroll, 0))
            .wrap(Wrap { trim: false })
            .style(Style::default().bg(PANEL).fg(INK))
            .block(
                Block::default()
                    .title(" Keyboard help · Up/Down scroll ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(PURPLE)),
            ),
            area,
        );
    }
    fn draw_prompt(&self, frame: &mut Frame) {
        let Some(prompt) = &self.prompt else {
            return;
        };
        let (title, hint) = match &prompt.kind {
            PromptKind::Recover(_) => (" Recover exact bytes ", "Enter a NEW output path. Existing files are never overwritten; failure may leave an empty/partial reserved file.".to_owned()),
            PromptKind::Rotate(_) => (" Schedule safe rotation ", format!("Destination provider ID. Source retained; independent placement checked by Core. Configured: {}", self.model.providers.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(", "))),
            PromptKind::Rename(_) => (" Rename metadata ", "New display name; content and local source are unchanged.".to_owned()),
            PromptKind::Restore => (" Restore catalog ", "Type RESTORE to authenticate the recovery copy and restore ONLY an absent primary. Existing primary catalogs are never overwritten.".to_owned()),
        };
        let area = overlay(frame.area(), 78, 11);
        frame.render_widget(Clear, area);
        let tail: String = prompt
            .input
            .chars()
            .rev()
            .take(area.width.saturating_sub(6) as usize)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        frame.render_widget(
            Paragraph::new(vec![
                Line::raw(hint),
                Line::raw(""),
                Line::styled(format!("> {tail}_"), Style::default().fg(TEAL)),
                Line::raw(""),
                Line::raw("Enter confirms · Esc cancels"),
            ])
            .wrap(Wrap { trim: false })
            .style(Style::default().bg(PANEL).fg(INK))
            .block(
                Block::default()
                    .title(title)
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(PURPLE)),
            ),
            area,
        );
    }
}
fn overlay(parent: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(parent.width.saturating_sub(2));
    let height = height.min(parent.height.saturating_sub(2));
    Rect::new(
        parent.x + (parent.width - width) / 2,
        parent.y + (parent.height - height) / 2,
        width,
        height,
    )
}
fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
fn evidence(at: Option<u64>) -> String {
    at.map(|n| format!("{n} ms since epoch (may be stale)"))
        .unwrap_or_else(|| "UNKNOWN / never checked".into())
}
fn evidence_color(health: &str) -> Color {
    if health == "verified" {
        TEAL
    } else {
        AMBER
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
