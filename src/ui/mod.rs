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
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Tabs, Wrap};
use ratatui::{Frame, Terminal};

use crate::account::{AccountProfile, now_utc_iso8601};
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{OfficialUsageState, ProviderUsageReport, collect_usage_all};
use crate::providers::{AuthStatus, InstallStatus, ProviderStatus, inspect_all};
use crate::storage::accounts::load_accounts;
use crate::storage::config::AppConfig;
use crate::system::paths::AppPaths;

const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Status = 0,
    Accounts = 1,
    Usage = 2,
}

impl ActiveTab {
    fn next(self) -> Self {
        match self {
            Self::Status => Self::Accounts,
            Self::Accounts => Self::Usage,
            Self::Usage => Self::Status,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Status => Self::Usage,
            Self::Accounts => Self::Status,
            Self::Usage => Self::Accounts,
        }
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
        Ok(Self {
            statuses: inspect_all(&runner, None),
            accounts: store.profiles().to_vec(),
            usage_reports: collect_usage_all(&runner, None),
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
}

impl TuiState {
    pub fn new(refresh_interval_secs: u64) -> Self {
        Self {
            active_tab: ActiveTab::Status,
            scroll: 0,
            data: TuiData::default(),
            refresh: RefreshState::Loading,
            refresh_interval_secs,
        }
    }

    /// Applies a refresh result; on failure the previous data stays visible.
    pub fn apply_refresh(&mut self, result: Result<TuiData, String>, at: String) {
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
            KeyCode::Tab | KeyCode::Right => state.select_tab(state.active_tab.next()),
            KeyCode::BackTab | KeyCode::Left => state.select_tab(state.active_tab.prev()),
            KeyCode::Char('1') => state.select_tab(ActiveTab::Status),
            KeyCode::Char('2') => state.select_tab(ActiveTab::Accounts),
            KeyCode::Char('3') => state.select_tab(ActiveTab::Usage),
            KeyCode::Down | KeyCode::Char('j') => state.scroll = state.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => state.scroll = state.scroll.saturating_sub(1),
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
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(frame.area());

    let titles = ["1: Status", "2: Accounts", "3: Usage"]
        .into_iter()
        .map(Line::from)
        .collect::<Vec<_>>();
    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::ALL).title("AgentDeck"))
        .select(state.active_tab as usize)
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, chunks[0]);

    let body_lines = match state.active_tab {
        ActiveTab::Status => render_status_lines(&state.data.statuses),
        ActiveTab::Accounts => render_account_lines(&state.data.accounts),
        ActiveTab::Usage => render_usage_lines(&state.data.usage_reports),
    };

    let body = Paragraph::new(body_lines)
        .block(Block::default().borders(Borders::ALL))
        .wrap(Wrap { trim: false })
        .scroll((state.scroll, 0));
    frame.render_widget(body, chunks[1]);

    let footer = Paragraph::new(vec![
        Line::from(refresh_status_span(state)),
        Line::from(vec![
            Span::raw("Tab/1-3: switch tab | j/k: scroll | r: refresh | q: quit "),
            Span::styled(
                format!("(auto refresh every {}s)", state.refresh_interval_secs),
                Style::default().fg(Color::DarkGray),
            ),
        ]),
    ]);
    frame.render_widget(footer, chunks[2]);
}

fn refresh_status_span(state: &TuiState) -> Span<'static> {
    match &state.refresh {
        RefreshState::Loading => Span::styled("Refreshing...", Style::default().fg(Color::Yellow)),
        RefreshState::Updated { at } => Span::styled(
            format!("Updated {at}"),
            Style::default().fg(Color::DarkGray),
        ),
        RefreshState::Failed { error } => Span::styled(
            format!("Refresh failed: {error}"),
            Style::default().fg(Color::Red),
        ),
    }
}

fn render_status_lines(statuses: &[ProviderStatus]) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for status in statuses {
        lines.push(Line::from(Span::styled(
            format!("{} ({})", status.display_name, status.provider),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        match &status.install {
            InstallStatus::Installed {
                executable,
                version,
            } => {
                let ver = version.as_deref().unwrap_or("unknown version");
                lines.push(Line::from(format!(
                    "  install: {} ({ver})",
                    executable.display()
                )));
            }
            InstallStatus::NotInstalled => {
                lines.push(Line::from("  install: not installed"));
            }
        }
        let auth_text = match &status.auth {
            AuthStatus::Authenticated { method, .. } => {
                format!("authenticated ({})", method.as_deref().unwrap_or("default"))
            }
            AuthStatus::Unauthenticated { .. } => "unauthenticated".to_string(),
            AuthStatus::Unsupported { reason } => format!("unsupported ({reason})"),
            AuthStatus::Unavailable { reason } => format!("unavailable ({reason})"),
        };
        lines.push(Line::from(format!("  auth: {auth_text}")));
        lines.push(Line::from(""));
    }
    lines
}

fn render_account_lines(accounts: &[AccountProfile]) -> Vec<Line<'static>> {
    if accounts.is_empty() {
        return vec![Line::from("No AgentDeck account profiles configured.")];
    }
    accounts
        .iter()
        .map(|acc| {
            let label = acc
                .display_label
                .as_deref()
                .map(|l| format!(" | label={l}"))
                .unwrap_or_default();
            Line::from(format!("{} / {}{}", acc.provider, acc.alias, label))
        })
        .collect()
}

fn render_usage_lines(reports: &[ProviderUsageReport]) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for report in reports {
        lines.push(Line::from(Span::styled(
            format!("{} ({})", report.display_name, report.provider),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        let official = match &report.official_state {
            OfficialUsageState::Available => "available".to_string(),
            OfficialUsageState::Unsupported { reason } => format!("unsupported ({reason})"),
            OfficialUsageState::Unavailable { reason } => format!("unavailable ({reason})"),
        };
        lines.push(Line::from(format!("  official_usage: {official}")));
        if report.metrics.is_empty() {
            lines.push(Line::from("  metrics: none collected"));
        } else {
            for m in &report.metrics {
                lines.push(Line::from(format!(
                    "  [{}] {}: {} {}",
                    m.source, m.name, m.value, m.unit
                )));
            }
        }
        lines.push(Line::from(""));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderId;
    use crate::providers::usage::{UsageMetric, UsageSource};
    use ratatui::backend::TestBackend;

    fn sample_data() -> TuiData {
        TuiData {
            statuses: vec![],
            accounts: vec![],
            usage_reports: vec![ProviderUsageReport {
                provider: ProviderId::Codex,
                display_name: "OpenAI Codex",
                official_state: OfficialUsageState::Unsupported {
                    reason: "interactive only",
                },
                metrics: vec![UsageMetric {
                    source: UsageSource::LocalSession,
                    name: "local_session_files".to_string(),
                    value: "3".to_string(),
                    unit: "files".to_string(),
                    reset_at: None,
                    note: None,
                }],
                observed_at: "2026-12-09T21:15:00Z".to_string(),
            }],
        }
    }

    #[test]
    fn tui_renders_all_tabs_and_refresh_states_on_test_backend() {
        let mut state = TuiState::new(60);
        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());

        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).expect("test terminal");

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
            for tab in [ActiveTab::Status, ActiveTab::Accounts, ActiveTab::Usage] {
                state.active_tab = tab;
                assert!(terminal.draw(|f| render(f, &state)).is_ok());
            }
        }
    }

    #[test]
    fn refresh_keeps_tab_and_scroll() {
        let mut state = TuiState::new(60);
        state.active_tab = ActiveTab::Usage;
        state.scroll = 4;

        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());
        assert_eq!(state.active_tab, ActiveTab::Usage);
        assert_eq!(state.scroll, 4);
        assert_eq!(state.data.usage_reports.len(), 1);
    }

    #[test]
    fn failed_refresh_keeps_previous_data_and_reports_error() {
        let mut state = TuiState::new(60);
        state.apply_refresh(Ok(sample_data()), "2026-12-09T21:15:00Z".to_string());

        state.apply_refresh(
            Err("accounts file invalid".to_string()),
            "later".to_string(),
        );
        assert_eq!(state.data.usage_reports.len(), 1);
        assert_eq!(
            state.refresh,
            RefreshState::Failed {
                error: "accounts file invalid".to_string()
            }
        );
    }
}
