//! Quota cards shared by `agentdeck usage` and the TUI.
//!
//! Every line is laid out for a known width and then cut to it, so nothing ever wraps:
//! columns shrink (reset text first, then the bar) before any text is truncated with `…`.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, parse_rfc3339,
};
use crate::providers::{AuthStatus, InstallStatus, ProviderStatus};

const INDENT: usize = 2;
const LABEL_MAX: usize = 18;
const RESET_MAX: usize = 26;
const BAR_MIN: usize = 6;
const BAR_MAX: usize = 30;
/// "100%" plus one space.
const PCT_WIDTH: usize = 5;

/// One styled piece of a line.
pub type Seg = (String, Style);
/// One display line, already fitted to the target width.
pub type SegLine = Vec<Seg>;

pub fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}

fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

/// Green when plenty is left, yellow when getting low, red when nearly out.
pub fn level_color(remaining: f64) -> Color {
    if remaining >= 50.0 {
        Color::Green
    } else if remaining >= 20.0 {
        Color::Yellow
    } else {
        Color::Red
    }
}

/// Builds the card for one provider: a header line, one line per quota window, and a
/// note line when the check failed or quota is not exposed.
#[cfg(test)]
pub fn card_lines(
    report: &ProviderUsageReport,
    status: Option<&ProviderStatus>,
    width: usize,
    now: i64,
) -> Vec<SegLine> {
    let cols = Columns::plan(&row_data(&quota_metrics(report), now), width);
    card_lines_with(report, status, width, now, &cols)
}

/// All cards, separated by blank lines, sharing one set of columns so every bar and
/// percentage lines up from card to card.
pub fn cards(
    reports: &[ProviderUsageReport],
    statuses: &[ProviderStatus],
    width: usize,
    now: i64,
) -> Vec<SegLine> {
    let all_rows: Vec<_> = reports
        .iter()
        .flat_map(|r| row_data(&quota_metrics(r), now))
        .collect();
    let cols = Columns::plan(&all_rows, width);

    let mut lines = Vec::new();
    for (idx, report) in reports.iter().enumerate() {
        if idx > 0 {
            lines.push(Vec::new());
        }
        let status = statuses.iter().find(|s| s.provider == report.provider);
        lines.extend(card_lines_with(report, status, width, now, &cols));
    }
    lines
}

fn quota_metrics(report: &ProviderUsageReport) -> Vec<&UsageMetric> {
    report
        .metrics
        .iter()
        .filter(|m| m.remaining_pct().is_some())
        .collect()
}

fn card_lines_with(
    report: &ProviderUsageReport,
    status: Option<&ProviderStatus>,
    width: usize,
    now: i64,
    cols: &Columns,
) -> Vec<SegLine> {
    let mut lines = vec![header_line(report, status, width)];
    let quota = quota_metrics(report);
    lines.extend(quota_rows(&quota, cols, width, now));

    match &report.official_state {
        OfficialUsageState::Available => {}
        OfficialUsageState::Unavailable { reason } => {
            let text = if quota.is_empty() {
                reason.clone()
            } else {
                format!("live check failed, showing last local session: {reason}")
            };
            lines.push(note_line("! ", &text, Color::Red, width));
        }
        OfficialUsageState::Unsupported { reason } => {
            lines.push(note_line("– ", reason, Color::DarkGray, width));
        }
    }
    lines
}

fn header_line(
    report: &ProviderUsageReport,
    status: Option<&ProviderStatus>,
    width: usize,
) -> SegLine {
    let live = matches!(report.official_state, OfficialUsageState::Available);
    let has_quota = report.metrics.iter().any(|m| m.remaining_pct().is_some());
    let (dot, badge) = match (&report.official_state, has_quota) {
        (OfficialUsageState::Available, _) => (Color::Green, source_badge(report)),
        (OfficialUsageState::Unavailable { .. }, true) => (Color::Yellow, "local log"),
        (OfficialUsageState::Unavailable { .. }, false) => (Color::Red, "unavailable"),
        (OfficialUsageState::Unsupported { .. }, _) => (Color::DarkGray, "no quota"),
    };

    let mut left: SegLine = vec![
        ("● ".to_string(), Style::default().fg(dot)),
        (report.provider.short_name().to_string(), bold()),
    ];
    if let Some(version) = status.and_then(version_of) {
        left.push((format!("  {version}"), dim()));
    }
    if let Some(auth) = status.and_then(auth_of) {
        left.push((format!(" · {auth}"), dim()));
    }

    let badge_style = if live {
        Style::default().fg(Color::Cyan)
    } else {
        dim()
    };
    right_align(left, (badge.to_string(), badge_style), width)
}

fn source_badge(report: &ProviderUsageReport) -> &'static str {
    match report.provider {
        crate::providers::ProviderId::Codex => "app-server",
        crate::providers::ProviderId::Claude => "/usage",
        crate::providers::ProviderId::Antigravity => "agy usage",
        crate::providers::ProviderId::Gemini => "/model",
    }
}

/// `2.1.346 (Claude Code)` -> `v2.1.346`; `codex-cli 0.80.0` -> `v0.80.0`.
fn version_of(status: &ProviderStatus) -> Option<String> {
    let InstallStatus::Installed {
        version: Some(raw), ..
    } = &status.install
    else {
        return None;
    };
    raw.split_whitespace()
        .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|v| format!("v{}", v.trim_start_matches('v')))
}

fn auth_of(status: &ProviderStatus) -> Option<String> {
    match &status.auth {
        AuthStatus::Authenticated { method, .. } => {
            Some(method.clone().unwrap_or_else(|| "signed in".to_string()))
        }
        AuthStatus::Unauthenticated { .. } => Some("signed out".to_string()),
        AuthStatus::Unsupported { .. } | AuthStatus::Unavailable { .. } => None,
    }
}

/// Column widths shared by every row of a card so bars and percentages line up.
struct Columns {
    label: usize,
    window: usize,
    bar: usize,
    reset: usize,
}

impl Columns {
    fn plan(rows: &[(String, String, f64, String)], width: usize) -> Self {
        let label = rows
            .iter()
            .map(|r| r.0.width())
            .max()
            .unwrap_or(0)
            .min(LABEL_MAX);
        let window = rows.iter().map(|r| r.1.width()).max().unwrap_or(0);
        let mut reset = rows
            .iter()
            .map(|r| r.3.width())
            .max()
            .unwrap_or(0)
            .min(RESET_MAX);

        let fixed = |reset: usize| {
            INDENT
                + label
                + 1
                + if window > 0 { window + 1 } else { 0 }
                + PCT_WIDTH
                + if reset > 0 { reset + 2 } else { 0 }
        };
        let mut room = width.saturating_sub(fixed(reset) + 1);
        if room < BAR_MIN && reset > 0 {
            reset = 0;
            room = width.saturating_sub(fixed(0) + 1);
        }
        let bar = if room >= BAR_MIN {
            room.min(BAR_MAX)
        } else {
            0
        };
        Self {
            label,
            window,
            bar,
            reset,
        }
    }
}

/// (label, window, remaining %, reset text) for each quota metric.
fn row_data(metrics: &[&UsageMetric], now: i64) -> Vec<(String, String, f64, String)> {
    metrics
        .iter()
        .map(|m| {
            (
                m.label.clone().unwrap_or_else(|| m.name.clone()),
                m.window.clone().unwrap_or_default(),
                m.remaining_pct().unwrap_or(0.0),
                reset_text(m.reset_at.as_deref(), now),
            )
        })
        .collect()
}

fn quota_rows(metrics: &[&UsageMetric], cols: &Columns, width: usize, now: i64) -> Vec<SegLine> {
    row_data(metrics, now)
        .into_iter()
        .zip(metrics)
        .map(|((label, window, pct, reset), metric)| {
            let color = level_color(pct);
            let label_style = if metric.source == UsageSource::LocalSession {
                dim()
            } else {
                Style::default()
            };
            let mut line: SegLine = vec![
                (" ".repeat(INDENT), Style::default()),
                (pad(&truncate(&label, cols.label), cols.label), label_style),
                (" ".to_string(), Style::default()),
            ];
            if cols.window > 0 {
                line.push((pad(&truncate(&window, cols.window), cols.window + 1), dim()));
            }
            if cols.bar > 0 {
                let (filled, empty) = bar_cells(pct, cols.bar);
                line.push(("█".repeat(filled), Style::default().fg(color)));
                line.push(("░".repeat(empty), dim()));
                line.push((" ".to_string(), Style::default()));
            }
            line.push((
                format!("{:>4}", format!("{}%", pct.round() as i64)),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ));
            if cols.reset > 0 && !reset.is_empty() {
                line.push(("  ".to_string(), Style::default()));
                line.push((truncate(&reset, cols.reset), dim()));
            }
            fit(line, width)
        })
        .collect()
}

/// A non-zero value always shows at least one filled cell.
pub fn bar_cells(pct: f64, width: usize) -> (usize, usize) {
    let clamped = pct.clamp(0.0, 100.0);
    let mut filled = ((clamped / 100.0) * width as f64).round() as usize;
    if clamped > 0.0 && filled == 0 {
        filled = 1;
    }
    let filled = filled.min(width);
    (filled, width - filled)
}

/// `[███░░░]` for plain-text output.
pub fn percent_bar_text(pct: f64, width: usize) -> String {
    let (filled, empty) = bar_cells(pct, width);
    format!("[{}{}]", "█".repeat(filled), "░".repeat(empty))
}

/// `↻ 2d 4h` for exact times, otherwise the provider's own wording without its time zone.
pub fn reset_text(reset_at: Option<&str>, now: i64) -> String {
    let Some(raw) = reset_at.map(str::trim).filter(|r| !r.is_empty()) else {
        return String::new();
    };
    if let Some(at) = parse_rfc3339(raw) {
        return format!("↻ {}", relative(at - now));
    }
    let text = raw.split(" (").next().unwrap_or(raw).trim();
    let text = text
        .strip_prefix("resets ")
        .or_else(|| text.strip_prefix("Resets "))
        .unwrap_or(text);
    format!("↻ {text}")
}

/// `2d 4h`, `3h 12m`, `45m`, `now`.
pub fn relative(secs: i64) -> String {
    if secs <= 0 {
        return "now".to_string();
    }
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    if d > 0 {
        format!("in {d}d {h}h")
    } else if h > 0 {
        format!("in {h}h {m}m")
    } else {
        format!("in {}m", m.max(1))
    }
}

fn note_line(mark: &str, text: &str, color: Color, width: usize) -> SegLine {
    fit(
        vec![
            (" ".repeat(INDENT), Style::default()),
            (mark.to_string(), Style::default().fg(color)),
            (text.to_string(), dim()),
        ],
        width,
    )
}

/// One-line summary of the lowest remaining quota across all cards.
pub fn summary_line(reports: &[ProviderUsageReport], width: usize) -> SegLine {
    let lowest = reports
        .iter()
        .flat_map(|r| r.metrics.iter().map(move |m| (r, m)))
        .filter_map(|(r, m)| m.remaining_pct().map(|pct| (r, m, pct)))
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let line = match lowest {
        None => vec![("No quota data yet".to_string(), dim())],
        Some((report, metric, pct)) => {
            let label = metric.label.clone().unwrap_or_else(|| metric.name.clone());
            let window = metric
                .window
                .as_deref()
                .map(|w| format!(" {w}"))
                .unwrap_or_default();
            vec![
                ("Lowest  ".to_string(), dim()),
                (
                    format!("{}%", pct.round() as i64),
                    Style::default()
                        .fg(level_color(pct))
                        .add_modifier(Modifier::BOLD),
                ),
                (
                    format!("  {} · {label}{window}", report.provider.short_name()),
                    Style::default(),
                ),
            ]
        }
    };
    fit(line, width)
}

/// Places `right` at the far end of the line, or drops it if there is no room.
pub fn right_align(left: SegLine, right: Seg, width: usize) -> SegLine {
    let used = seg_width(&left);
    let right_width = right.0.width();
    if used + 2 + right_width > width {
        return fit(left, width);
    }
    let mut line = left;
    line.push((" ".repeat(width - used - right_width), Style::default()));
    line.push(right);
    line
}

pub fn seg_width(line: &[Seg]) -> usize {
    line.iter().map(|(text, _)| text.width()).sum()
}

/// Cuts a line to `width` display cells, ending with `…` when something was removed.
pub fn fit(line: SegLine, width: usize) -> SegLine {
    if seg_width(&line) <= width {
        return line;
    }
    if width == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut left = width - 1;
    for (text, style) in line {
        let w = text.width();
        if w <= left {
            left -= w;
            out.push((text, style));
            continue;
        }
        let cut = truncate_cells(&text, left);
        if !cut.is_empty() {
            out.push((cut, style));
        }
        out.push(("…".to_string(), style));
        return out;
    }
    out
}

/// Truncates plain text to `max` cells, marking the cut with `…`.
pub fn truncate(text: &str, max: usize) -> String {
    if text.width() <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    format!("{}…", truncate_cells(text, max - 1))
}

fn truncate_cells(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > max {
            break;
        }
        used += w;
        out.push(ch);
    }
    out
}

/// Left-aligns `text` in `width` cells.
pub fn pad(text: &str, width: usize) -> String {
    let w = text.width();
    if w >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - w))
    }
}

pub fn to_line(line: SegLine) -> Line<'static> {
    Line::from(
        line.into_iter()
            .map(|(text, style)| Span::styled(text, style))
            .collect::<Vec<_>>(),
    )
}

/// Renders a line for plain terminal output, with ANSI colours when `color` is set.
pub fn to_ansi(line: &[Seg], color: bool) -> String {
    let mut out = String::new();
    for (text, style) in line {
        let code = color.then(|| ansi_code(*style)).flatten();
        match code {
            Some(code) => out.push_str(&format!("\x1b[{code}m{text}\x1b[0m")),
            None => out.push_str(text),
        }
    }
    out.trim_end().to_string()
}

fn ansi_code(style: Style) -> Option<String> {
    let mut codes = Vec::new();
    if style.add_modifier.contains(Modifier::BOLD) {
        codes.push("1");
    }
    match style.fg {
        Some(Color::Red) => codes.push("31"),
        Some(Color::Green) => codes.push("32"),
        Some(Color::Yellow) => codes.push("33"),
        Some(Color::Cyan) => codes.push("36"),
        Some(Color::DarkGray) => codes.push("90"),
        _ => {}
    }
    (!codes.is_empty()).then(|| codes.join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderId;

    fn report(metrics: Vec<UsageMetric>) -> ProviderUsageReport {
        ProviderUsageReport {
            provider: ProviderId::Antigravity,
            display_name: ProviderId::Antigravity.display_name(),
            official_state: OfficialUsageState::Available,
            metrics,
            observed_at: "2026-12-14T00:00:00Z".to_string(),
        }
    }

    fn sample() -> ProviderUsageReport {
        report(vec![
            UsageMetric::quota(
                UsageSource::Official,
                "gemini-5h",
                "Gemini",
                Some("5h"),
                80.0,
                Some("2026-12-14T02:16:00Z".to_string()),
            ),
            UsageMetric::quota(
                UsageSource::Official,
                "gemini-weekly",
                "Gemini",
                Some("7d"),
                3.19,
                Some("Dec 19, 8pm (Asia/Ho_Chi_Minh)".to_string()),
            ),
        ])
    }

    #[test]
    fn card_lines_never_exceed_the_width() {
        let now = parse_rfc3339("2026-12-14T00:00:00Z").unwrap_or(0);
        for width in [0, 1, 10, 20, 30, 45, 60, 80, 120, 200] {
            for line in card_lines(&sample(), None, width, now) {
                assert!(seg_width(&line) <= width, "width {width}: {line:?}");
            }
        }
    }

    #[test]
    fn card_rows_align_and_show_reset() {
        let now = parse_rfc3339("2026-12-14T00:00:00Z").unwrap_or(0);
        let lines: Vec<String> = card_lines(&sample(), None, 80, now)
            .iter()
            .map(|l| to_ansi(l, false))
            .collect();
        assert!(lines[0].starts_with("● Antigravity"), "{lines:?}");
        assert!(lines[0].ends_with("agy usage"), "{lines:?}");
        assert!(lines[1].contains("Gemini 5h"), "{lines:?}");
        assert!(lines[1].contains(" 80%  ↻ in 2h 16m"), "{lines:?}");
        assert!(lines[2].contains("  3%  ↻ Dec 19, 8pm"), "{lines:?}");
        assert_eq!(lines[1].find('%'), lines[2].find('%'));
    }

    #[test]
    fn narrow_cards_drop_reset_before_bar() {
        let now = parse_rfc3339("2026-12-14T00:00:00Z").unwrap_or(0);
        let lines = card_lines(&sample(), None, 28, now);
        let text = to_ansi(&lines[1], false);
        assert!(text.contains('█'), "{text}");
        assert!(!text.contains('↻'), "{text}");
    }

    #[test]
    fn cards_share_columns_across_providers() {
        let now = parse_rfc3339("2026-12-14T00:00:00Z").unwrap_or(0);
        let mut other = report(vec![UsageMetric::quota(
            UsageSource::Official,
            "week-all-models",
            "All models",
            Some("7d"),
            53.0,
            None,
        )]);
        other.provider = ProviderId::Claude;
        let lines: Vec<String> = cards(&[other, sample()], &[], 80, now)
            .iter()
            .map(|l| to_ansi(l, false))
            .collect();
        let pct_columns: Vec<usize> = lines
            .iter()
            .filter(|l| l.contains('%'))
            .filter_map(|l| l.find('%'))
            .collect();
        assert_eq!(pct_columns.len(), 3, "{lines:?}");
        assert!(pct_columns.windows(2).all(|w| w[0] == w[1]), "{lines:?}");
        assert!(
            lines.iter().any(String::is_empty),
            "cards are separated: {lines:?}"
        );
    }

    #[test]
    fn fit_marks_truncation() {
        let line = vec![("abcdef".to_string(), Style::default())];
        assert_eq!(to_ansi(&fit(line, 4), false), "abc…");
        assert_eq!(truncate("hello", 5), "hello");
        assert_eq!(truncate("hello!", 5), "hell…");
    }

    #[test]
    fn bar_never_hides_a_nonzero_value() {
        assert_eq!(bar_cells(0.4, 20), (1, 19));
        assert_eq!(bar_cells(100.0, 20), (20, 0));
        assert_eq!(bar_cells(0.0, 20), (0, 20));
    }
}
