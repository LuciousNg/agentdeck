pub mod quota_view;

use std::io::{self, Stdout};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use ratatui::{Frame, Terminal};

use crate::account::{AccountProfile, now_utc_iso8601};
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{ProviderUsageReport, collect_usage_all, now_unix};
use crate::providers::{AuthStatus, InstallStatus, ProviderStatus, inspect_all};
use crate::storage::accounts::load_accounts;
use crate::storage::config::AppConfig;
use crate::system::paths::AppPaths;
use crate::ui::quota_view::{SegLine, dim, fit, pad, right_align, to_line, truncate};

const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(120);
const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
const ACCENT: Color = Color::Cyan;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Usage = 0,
    Status = 1,
    Accounts = 2,
}

impl ActiveTab {
    const ALL: [Self; 3] = [Self::Usage, Self::Status, Self::Accounts];

    fn title(self) -> &'static str {
        match self {
            Self::Usage => "Usage",
            Self::Status => "Status",
            Self::Accounts => "Accounts",
        }
    }

    fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        Self::ALL[(self as usize + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Snapshot of provider, account, and usage data shown by the TUI.
#[derive(Debug, Clone, Default)]
pub struct TuiData {
    pub statuses: Vec<ProviderStatus>,
    pub accounts: Vec<AccountProfile>,
    pub usage_reports: Vec<ProviderUsageReport>,
}

impl TuiData {
    /// Collects a fresh snapshot through the same services used by the CLI.
    pub fn load(paths: &AppPaths) -> Result<Self, AppError> {
        let store = load_accounts(&paths.accounts_file)?;
        let runner = SystemCommandRunner;
        let (statuses, usage_reports) = thread::scope(|scope| {
            let statuses = scope.spawn(|| inspect_all(&runner, None));
            let usage = collect_usage_all(&runner, None);
            (statuses.join().unwrap_or_default(), usage)
        });
        Ok(Self {
            statuses,
            accounts: store.profiles().to_vec(),
            usage_reports,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshState {
    Loading,
    Updated { at: String },
    Failed { error: String },
}

pub struct TuiState {
    pub active_tab: ActiveTab,
    pub scroll: u16,
    pub data: TuiData,
    pub refresh: RefreshState,
    pub refresh_interval_secs: u64,
    /// Whether any refresh has finished, so the first load can show a placeholder.
    pub loaded_once: bool,
    pub tick: usize,
}

impl TuiState {
    pub fn new(refresh_interval_secs: u64) -> Self {
        Self {
            active_tab: ActiveTab::Usage,
            scroll: 0,
            data: TuiData::default(),
            refresh: RefreshState::Loading,
            refresh_interval_secs,
            loaded_once: false,
            tick: 0,
        }
    }

    /// Applies a refresh result; on failure the previous data stays visible.
    pub fn apply_refresh(&mut self, result: Result<TuiData, String>, at: String) {
        self.loaded_once = true;
        match result {
            Ok(data) => {
                self.data = data;
                self.refresh = RefreshState::Updated { at };
            }
            Err(error) => self.refresh = RefreshState::Failed { error },
        }
    }

    fn select_tab(&mut self, tab: ActiveTab) {
        self.active_tab = tab;
        self.scroll = 0;
    }
}

/// Runs a data refresh on a background thread so the UI stays responsive.
struct Refresher {
    paths: AppPaths,
    pending: Option<Receiver<Result<TuiData, String>>>,
    last_started: Option<Instant>,
}

impl Refresher {
    fn new(paths: &AppPaths) -> Self {
        Self {
            paths: paths.clone(),
            pending: None,
            last_started: None,
        }
    }

    fn start(&mut self, state: &mut TuiState) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let paths = self.paths.clone();
        thread::spawn(move || {
            let _ = tx.send(TuiData::load(&paths).map_err(|err| err.to_string()));
        });
        self.pending = Some(rx);
        self.last_started = Some(Instant::now());
        state.refresh = RefreshState::Loading;
    }

    fn is_due(&self, interval: Duration) -> bool {
        self.pending.is_none() && self.last_started.is_none_or(|t| t.elapsed() >= interval)
    }

    fn poll(&mut self, state: &mut TuiState) {
        let Some(rx) = &self.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("refresh worker stopped unexpectedly".to_string())
            }
        };
        self.pending = None;
        state.apply_refresh(result, now_utc_iso8601());
    }
}

/// Runs the interactive terminal UI using the shared application services.
pub fn run(paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    logger.debug("tui", "loading configuration for TUI");
    let (cfg, _) = AppConfig::load_for_paths(paths)?;
    let mut state = TuiState::new(cfg.refresh_interval_secs);

    enable_raw_mode().map_err(|err| AppError::io("enable terminal raw mode", None, err))?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen) {
        let _ = disable_raw_mode();
        return Err(AppError::io("enter alternate screen", None, err));
    }

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(term) => term,
        Err(err) => {
            let _ = disable_raw_mode();
            return Err(AppError::io("initialize terminal backend", None, err));
        }
    };

    let loop_res = run_event_loop(&mut terminal, &mut state, paths);

    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();

    loop_res
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    state: &mut TuiState,
    paths: &AppPaths,
) -> Result<(), AppError> {
    let mut refresher = Refresher::new(paths);
    let interval = Duration::from_secs(state.refresh_interval_secs);

    loop {
        refresher.poll(state);
        if refresher.is_due(interval) {
            refresher.start(state);
        }
        state.tick = state.tick.wrapping_add(1);

        terminal
            .draw(|frame| render(frame, state))
            .map_err(|err| AppError::io("draw TUI frame", None, err))?;

        if !event::poll(EVENT_POLL_INTERVAL)
            .map_err(|err| AppError::io("poll terminal events", None, err))?
        {
            continue;
        }
        let ev = event::read().map_err(|err| AppError::io("read terminal event", None, err))?;
        let Event::Key(key) = ev else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                state.select_tab(state.active_tab.next());
            }
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                state.select_tab(state.active_tab.prev());
            }
            KeyCode::Char('1') => state.select_tab(ActiveTab::Usage),
            KeyCode::Char('2') => state.select_tab(ActiveTab::Status),
            KeyCode::Char('3') => state.select_tab(ActiveTab::Accounts),
            KeyCode::Down | KeyCode::Char('j') => state.scroll = state.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => state.scroll = state.scroll.saturating_sub(1),
            KeyCode::PageDown => state.scroll = state.scroll.saturating_add(10),
            KeyCode::PageUp => state.scroll = state.scroll.saturating_sub(10),
            KeyCode::Home | KeyCode::Char('g') => state.scroll = 0,
            KeyCode::Char('r') => refresher.start(state),
            _ => {}
        }
    }
    Ok(())
}

pub fn render(frame: &mut Frame<'_>, state: &TuiState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(frame.area());

    frame.render_widget(
        Paragraph::new(header_line(state, chunks[0].width)),
        chunks[0],
    );
    render_body(frame, state, chunks[1]);
    frame.render_widget(
        Paragraph::new(footer_line(state, chunks[2].width)),
        chunks[2],
    );
}

/// ` AgentDeck  1 Usage  2 Status  3 Accounts            ⠋ checking quota…`
fn header_line(state: &TuiState, width: u16) -> Line<'static> {
    let mut left: SegLine = vec![(
        " AgentDeck ".to_string(),
        Style::default()
            .fg(Color::Black)
            .bg(ACCENT)
            .add_modifier(Modifier::BOLD),
    )];
    for tab in ActiveTab::ALL {
        let text = format!(" {} {} ", tab as usize + 1, tab.title());
        let style = if tab == state.active_tab {
            Style::default()
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            dim()
        };
        left.push((" ".to_string(), Style::default()));
        left.push((text, style));
    }

    let right = match &state.refresh {
        RefreshState::Loading => (
            format!("{} checking quota… ", SPINNER[state.tick % SPINNER.len()]),
            Style::default().fg(Color::Yellow),
        ),
        RefreshState::Updated { at } => (format!("✓ updated {} ", clock(at)), dim()),
        RefreshState::Failed { .. } => (
            "✗ refresh failed ".to_string(),
            Style::default().fg(Color::Red),
        ),
    };
    to_line(right_align(left, right, width as usize))
}

fn footer_line(state: &TuiState, width: u16) -> Line<'static> {
    let keys = [
        ("←/→", "tab"),
        ("↑/↓", "scroll"),
        ("r", "refresh"),
        ("q", "quit"),
    ];
    let mut left: SegLine = vec![(" ".to_string(), Style::default())];
    for (key, action) in keys {
        left.push((key.to_string(), Style::default().fg(ACCENT)));
        left.push((format!(" {action}   "), dim()));
    }
    let right = match &state.refresh {
        RefreshState::Failed { error } => (
            truncate(error, (width as usize).saturating_sub(30).max(10)) + " ",
            Style::default().fg(Color::Red),
        ),
        _ => (format!("auto {}s ", state.refresh_interval_secs), dim()),
    };
    to_line(right_align(left, right, width as usize))
}

/// `2026-12-14T05:29:33Z` -> `05:29:33 UTC`.
fn clock(iso: &str) -> String {
    iso.get(11..19)
        .map(|t| format!("{t} UTC"))
        .unwrap_or_else(|| iso.to_string())
}

fn render_body(frame: &mut Frame<'_>, state: &TuiState, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(dim())
        .title(
            Line::from(format!(" {} ", state.active_tab.title()))
                .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        );
    let inner = block.inner(area);
    // One column of padding on each side inside the border.
    let width = inner.width.saturating_sub(2) as usize;

    let lines: Vec<SegLine> = match state.active_tab {
        ActiveTab::Usage => usage_lines(state, width),
        ActiveTab::Status => status_lines(&state.data.statuses, width),
        ActiveTab::Accounts => account_lines(&state.data.accounts, width),
    };

    let max_scroll = lines.len().saturating_sub(inner.height as usize) as u16;
    let scroll = state.scroll.min(max_scroll);
    let text: Vec<Line<'static>> = lines
        .into_iter()
        .map(|mut line| {
            line.insert(0, (" ".to_string(), Style::default()));
            to_line(line)
        })
        .collect();
    frame.render_widget(Paragraph::new(text).block(block).scroll((scroll, 0)), area);
}

fn usage_lines(state: &TuiState, width: usize) -> Vec<SegLine> {
    let reports = &state.data.usage_reports;
    if reports.is_empty() {
        let text = if state.loaded_once {
            "No provider CLI (codex, claude, agy, gemini) was found on PATH."
        } else {
            "Asking each provider CLI for its quota…"
        };
        return vec![fit(vec![(text.to_string(), dim())], width)];
    }

    let mut lines = vec![quota_view::summary_line(reports, width), Vec::new()];
    lines.extend(quota_view::cards(
        reports,
        &state.data.statuses,
        width,
        now_unix(),
    ));
    lines
}

fn status_lines(statuses: &[ProviderStatus], width: usize) -> Vec<SegLine> {
    if statuses.is_empty() {
        return vec![fit(vec![("Checking providers…".to_string(), dim())], width)];
    }
    let key = |text: &str| (pad(text, 9), dim());
    let mut lines = Vec::new();
    for (idx, status) in statuses.iter().enumerate() {
        if idx > 0 {
            lines.push(Vec::new());
        }
        let installed = matches!(status.install, InstallStatus::Installed { .. });
        let dot = if installed {
            Color::Green
        } else {
            Color::DarkGray
        };
        lines.push(right_align(
            vec![
                ("● ".to_string(), Style::default().fg(dot)),
                (
                    status.provider.short_name().to_string(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
            ],
            (status.provider.executable().to_string(), dim()),
            width,
        ));

        let install = match &status.install {
            InstallStatus::Installed {
                executable,
                version,
            } => format!(
                "{} ({})",
                executable.display(),
                version.as_deref().unwrap_or("unknown version")
            ),
            InstallStatus::NotInstalled => "not installed".to_string(),
        };
        lines.push(fit(
            vec![
                ("  ".to_string(), Style::default()),
                key("install"),
                (install, Style::default()),
            ],
            width,
        ));

        let (auth, color) = match &status.auth {
            AuthStatus::Authenticated { method, .. } => (
                format!("signed in ({})", method.as_deref().unwrap_or("default")),
                Color::Green,
            ),
            AuthStatus::Unauthenticated { .. } => ("signed out".to_string(), Color::Red),
            AuthStatus::Unsupported { reason } => {
                (format!("not reported: {reason}"), Color::DarkGray)
            }
            AuthStatus::Unavailable { reason } => (format!("unavailable: {reason}"), Color::Yellow),
        };
        lines.push(fit(
            vec![
                ("  ".to_string(), Style::default()),
                key("auth"),
                (auth, Style::default().fg(color)),
            ],
            width,
        ));
    }
    lines
}

fn account_lines(accounts: &[AccountProfile], width: usize) -> Vec<SegLine> {
    if accounts.is_empty() {
        return vec![
            fit(vec![("No account profiles yet.".to_string(), dim())], width),
            fit(
                vec![(
                    "Add one with: agentdeck account add <provider> <alias>".to_string(),
                    dim(),
                )],
                width,
            ),
        ];
    }
    let provider_w = accounts
        .iter()
        .map(|a| a.provider.short_name().len())
        .max()
        .unwrap_or(0);
    let alias_w = accounts
        .iter()
        .map(|a| a.alias.len())
        .max()
        .unwrap_or(0)
        .min(20);
    let mut lines = vec![fit(
        vec![
            (pad("PROVIDER", provider_w + 2), dim()),
            (pad("ALIAS", alias_w + 2), dim()),
            ("LABEL".to_string(), dim()),
        ],
        width,
    )];
    for acc in accounts {
        lines.push(fit(
            vec![
                (
                    pad(acc.provider.short_name(), provider_w + 2),
                    Style::default(),
                ),
                (
                    pad(&truncate(&acc.alias, alias_w), alias_w + 2),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                (acc.display_label.clone().unwrap_or_default(), dim()),
            ],
            width,
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderId;
    use crate::providers::usage::{OfficialUsageState, UsageMetric, UsageSource};
    use ratatui::backend::TestBackend;
    use std::path::PathBuf;

    fn sample_data() -> TuiData {
        TuiData {
            statuses: vec![ProviderStatus {
                provider: ProviderId::Claude,
                display_name: "Anthropic Claude Code",
                install: InstallStatus::Installed {
                    executable: PathBuf::from(
                        "/a/very/long/path/that/would/normally/wrap/inside/a/narrow/terminal/claude",
                    ),
                    version: Some("2.1.346 (Claude Code)".to_string()),
                },
                auth: AuthStatus::Authenticated {
                    method: Some("claude.ai".to_string()),
                    detail: None,
                },
                switch_support: ProviderId::Claude.switch_support(),
            }],
            accounts: vec![],
            usage_reports: vec![
                ProviderUsageReport {
                    provider: ProviderId::Claude,
                    display_name: "Anthropic Claude Code",
                    official_state: OfficialUsageState::Available,
                    metrics: vec![UsageMetric::quota(
                        UsageSource::Official,
                        "session",
                        "Session",
                        Some("5h"),
                        56.0,
                        Some("Dec 14, 12:30pm (Asia/Ho_Chi_Minh)".to_string()),
                    )],
                    observed_at: "2026-12-09T21:15:00Z".to_string(),
                },
                ProviderUsageReport {
                    provider: ProviderId::Gemini,
                    display_name: "Google Gemini CLI",
                    official_state: OfficialUsageState::Unsupported {
                        reason: "Gemini CLI shows quota only when signed in with Google; this login uses an API key",
                    },
                    metrics: vec![],
                    observed_at: "2026-12-09T21:15:00Z".to_string(),
                },
            ],
        }
    }

    /// Every row of the buffer must be complete text: nothing may spill onto a second line.
    fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn tui_renders_all_tabs_and_refresh_states_at_any_width() {
        let mut state = TuiState::new(60);
        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());

        for (w, h) in [(30, 12), (60, 20), (80, 24), (140, 40)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("test terminal");
            for refresh in [
                RefreshState::Loading,
                RefreshState::Updated {
                    at: "2026-12-09T21:15:00Z".to_string(),
                },
                RefreshState::Failed {
                    error: "boom".to_string(),
                },
            ] {
                state.refresh = refresh;
                for tab in ActiveTab::ALL {
                    state.active_tab = tab;
                    assert!(terminal.draw(|f| render(f, &state)).is_ok());
                }
            }
        }
    }

    #[test]
    fn long_text_is_cut_with_ellipsis_instead_of_wrapping() {
        let mut state = TuiState::new(60);
        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).expect("test terminal");

        state.active_tab = ActiveTab::Usage;
        assert!(terminal.draw(|f| render(f, &state)).is_ok());
        let screen = rows(&terminal);
        let gemini_note = screen
            .iter()
            .find(|row| row.contains("Gemini CLI shows"))
            .expect("gemini note row");
        assert!(gemini_note.contains('…'), "{gemini_note}");
        assert!(
            !screen
                .iter()
                .any(|row| row.trim_start_matches(['│', ' ']).starts_with("this login")),
            "note wrapped onto a second row: {screen:#?}"
        );
        assert!(screen.iter().any(|row| row.contains("56%")), "{screen:#?}");

        state.active_tab = ActiveTab::Status;
        assert!(terminal.draw(|f| render(f, &state)).is_ok());
        let screen = rows(&terminal);
        let install = screen
            .iter()
            .find(|row| row.contains("install"))
            .expect("install row");
        assert!(install.contains('…'), "{install}");
    }

    #[test]
    fn refresh_keeps_tab_and_scroll() {
        let mut state = TuiState::new(60);
        state.active_tab = ActiveTab::Status;
        state.scroll = 4;

        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());
        assert_eq!(state.active_tab, ActiveTab::Status);
        assert_eq!(state.scroll, 4);
        assert_eq!(state.data.usage_reports.len(), 2);
    }

    #[test]
    fn failed_refresh_keeps_previous_data_and_reports_error() {
        let mut state = TuiState::new(60);
        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());

        state.apply_refresh(
            Err("accounts file invalid".to_string()),
            "later".to_string(),
        );
        assert_eq!(state.data.usage_reports.len(), 2);
        assert_eq!(
            state.refresh,
            RefreshState::Failed {
                error: "accounts file invalid".to_string()
            }
        );
    }

    #[test]
    fn tabs_cycle_in_both_directions() {
        assert_eq!(ActiveTab::Usage.next(), ActiveTab::Status);
        assert_eq!(ActiveTab::Accounts.next(), ActiveTab::Usage);
        assert_eq!(ActiveTab::Usage.prev(), ActiveTab::Accounts);
    }
}
