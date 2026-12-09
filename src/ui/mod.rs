use std::io::{self, Stdout};
use std::time::Duration;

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

use crate::account::AccountProfile;
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{OfficialUsageState, ProviderUsageReport, collect_usage_all};
use crate::providers::{AuthStatus, InstallStatus, ProviderStatus, inspect_all};
use crate::storage::accounts::load_accounts;
use crate::storage::config::AppConfig;
use crate::system::paths::AppPaths;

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

pub struct TuiState {
    pub active_tab: ActiveTab,
    pub scroll: u16,
    pub statuses: Vec<ProviderStatus>,
    pub accounts: Vec<AccountProfile>,
    pub usage_reports: Vec<ProviderUsageReport>,
    pub refresh_interval_secs: u64,
}

impl TuiState {
    pub fn load(paths: &AppPaths) -> Result<Self, AppError> {
        let (cfg, _) = AppConfig::load_for_paths(paths)?;
        let store = load_accounts(&paths.accounts_file)?;
        let runner = SystemCommandRunner;
        let statuses = inspect_all(&runner, None);
        let usage_reports = collect_usage_all(&runner, None);

        Ok(Self {
            active_tab: ActiveTab::Status,
            scroll: 0,
            statuses,
            accounts: store.profiles().to_vec(),
            usage_reports,
            refresh_interval_secs: cfg.refresh_interval_secs,
        })
    }
}

/// Runs the interactive terminal UI using the shared application services.
pub fn run(paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    logger.debug("tui", "loading initial state for TUI");
    let mut state = TuiState::load(paths)?;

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
    loop {
        terminal
            .draw(|frame| render(frame, state))
            .map_err(|err| AppError::io("draw TUI frame", None, err))?;

        if event::poll(Duration::from_millis(250))
            .map_err(|err| AppError::io("poll terminal events", None, err))?
        {
            let ev = event::read().map_err(|err| AppError::io("read terminal event", None, err))?;
            if let Event::Key(key) = ev
                && key.kind == KeyEventKind::Press
            {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Tab | KeyCode::Right => {
                        state.active_tab = state.active_tab.next();
                        state.scroll = 0;
                    }
                    KeyCode::BackTab | KeyCode::Left => {
                        state.active_tab = state.active_tab.prev();
                        state.scroll = 0;
                    }
                    KeyCode::Char('1') => {
                        state.active_tab = ActiveTab::Status;
                        state.scroll = 0;
                    }
                    KeyCode::Char('2') => {
                        state.active_tab = ActiveTab::Accounts;
                        state.scroll = 0;
                    }
                    KeyCode::Char('3') => {
                        state.active_tab = ActiveTab::Usage;
                        state.scroll = 0;
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        state.scroll = state.scroll.saturating_add(1);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        state.scroll = state.scroll.saturating_sub(1);
                    }
                    KeyCode::Char('r') => {
                        *state = TuiState::load(paths)?;
                    }
                    _ => {}
                }
            }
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
        ActiveTab::Status => render_status_lines(&state.statuses),
        ActiveTab::Accounts => render_account_lines(&state.accounts),
        ActiveTab::Usage => render_usage_lines(&state.usage_reports),
    };

    let body = Paragraph::new(body_lines)
        .block(Block::default().borders(Borders::ALL))
        .wrap(Wrap { trim: false })
        .scroll((state.scroll, 0));
    frame.render_widget(body, chunks[1]);

    let footer = Paragraph::new(Line::from(vec![
        Span::raw("Tab/1-3: switch tab | j/k: scroll | r: refresh | q: quit "),
        Span::styled(
            format!("(refresh_interval={}s)", state.refresh_interval_secs),
            Style::default().fg(Color::DarkGray),
        ),
    ]));
    frame.render_widget(footer, chunks[2]);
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

    #[test]
    fn tui_renders_all_tabs_on_test_backend() {
        let mut state = TuiState {
            active_tab: ActiveTab::Status,
            scroll: 0,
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
            refresh_interval_secs: 60,
        };

        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).expect("test terminal");

        for tab in [ActiveTab::Status, ActiveTab::Accounts, ActiveTab::Usage] {
            state.active_tab = tab;
            assert!(terminal.draw(|f| render(f, &state)).is_ok());
        }
    }
}
