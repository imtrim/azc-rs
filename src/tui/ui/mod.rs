mod content;
mod detail;
mod overlays;
mod overview;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph},
};

use super::{
    app::{App, DomainKind, Focus, Level, Section, UpdateState},
    theme::Palette,
};
use crate::{
    config::Icons,
    util::{self, Tone, money},
};

pub fn tone_color(p: &Palette, t: Tone) -> Color {
    match t {
        Tone::Good => p.success,
        Tone::Warn => p.warning,
        Tone::Bad => p.error,
        Tone::Info => p.accent,
        Tone::Dim => p.dim,
    }
}

pub fn bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(Modifier::BOLD)
}

pub fn panel<'a>(p: &Palette, title: impl Into<Line<'a>>, color: Color) -> Block<'a> {
    let title: Line<'a> = title.into();
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .padding(Padding::horizontal(1))
        .title(title.style(bold(p.title)))
}

pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2)).max(1);
    let h = h.min(area.height.saturating_sub(2)).max(1);
    Rect::new(area.x + area.width.saturating_sub(w) / 2, area.y + area.height.saturating_sub(h) / 2, w, h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Overview,
    Services,
    Domains,
    Account,
    Settings,
}

impl Group {
    pub const fn of(s: &Section) -> Self {
        match s {
            Section::Overview => Self::Overview,
            Section::Settings => Self::Settings,
            Section::Services(_) => Self::Services,
            Section::Domains(_) => Self::Domains,
            Section::Finance
            | Section::Tickets
            | Section::Notifications
            | Section::SshKeys
            | Section::ApiKeys
            | Section::Sessions
            | Section::Bonuses
            | Section::Referral => Self::Account,
        }
    }

    pub const fn is_leaf(self) -> bool {
        matches!(self, Self::Overview | Self::Settings)
    }

    pub const fn icon(self, set: Icons) -> &'static str {
        match (set, self) {
            (Icons::Nerd, Self::Overview) => "\u{f0e4}",
            (Icons::Nerd, Self::Services) => "\u{f233}",
            (Icons::Nerd, Self::Domains) => "\u{f0ac}",
            (Icons::Nerd, Self::Account) => "\u{f007}",
            (Icons::Nerd, Self::Settings) => "\u{f013}",
            (Icons::Unicode, Self::Overview) => "◔",
            (Icons::Unicode, Self::Services) => "▤",
            (Icons::Unicode, Self::Domains) => "◍",
            (Icons::Unicode, Self::Account) => "◉",
            (Icons::Unicode, Self::Settings) => "⚙",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "OVERVIEW",
            Self::Services => "SERVICES",
            Self::Domains => "DOMAINS",
            Self::Account => "ACCOUNT",
            Self::Settings => "SETTINGS",
        }
    }

    pub const fn color(self, p: &Palette) -> Color {
        match self {
            Self::Overview => p.accent,
            Self::Services => p.success,
            Self::Domains => p.header,
            Self::Account => p.title,
            Self::Settings => p.warning,
        }
    }
}

pub fn section_color(p: &Palette, s: &Section) -> Color {
    Group::of(s).color(p)
}

pub fn section_title(s: &Section) -> String {
    match s {
        Section::Overview => "Overview".into(),
        Section::Services(None) => "All".into(),
        Section::Services(Some(key)) => util::category_label(key).into(),
        Section::Domains(k) => k.label().into(),
        Section::SshKeys => "SSH keys".into(),
        Section::Finance => "Billing".into(),
        Section::Tickets => "Tickets".into(),
        Section::Notifications => "Notifications".into(),
        Section::ApiKeys => "API keys".into(),
        Section::Sessions => "Sessions".into(),
        Section::Bonuses => "Bonuses".into(),
        Section::Referral => "Referral".into(),
        Section::Settings => "Settings".into(),
    }
}

pub struct Count {
    pub total: String,
    pub unread: usize,
    pub badge: Option<String>,
}

pub fn section_count(app: &App, s: &Section) -> Option<Count> {
    let d = &app.data;
    let plain = |n: usize| Some(Count { total: n.to_string(), unread: 0, badge: None });
    match s {
        Section::Overview => None,
        Section::Settings => {
            let new = matches!(app.update, UpdateState::Available(_));
            new.then(|| Count { total: String::new(), unread: 0, badge: Some("⬆ new".into()) })
        }
        Section::Services(sel) => {
            let list = d.services.data.as_ref()?;
            let n = list
                .iter()
                .filter(|x| {
                    let c = app.category(x);
                    sel.as_deref().map_or(c != util::DOMAIN, |k| c == k)
                })
                .count();
            plain(n)
        }
        Section::Domains(k) => {
            let bought = d.services.data.as_ref().map(|l| l.iter().filter(|s| app.category(s) == util::DOMAIN).count());
            let added = d.domains.data.as_ref().map(Vec::len);
            match k {
                DomainKind::All if bought.is_none() && added.is_none() => None,
                DomainKind::All => plain(bought.unwrap_or(0) + added.unwrap_or(0)),
                DomainKind::Purchased => plain(bought?),
                DomainKind::Added => plain(added?),
            }
        }
        Section::SshKeys => plain(d.ssh_keys.data.as_ref()?.len()),
        Section::Finance => {
            let n = d.transactions.data.as_ref()?.len();
            Some(Count { total: if n >= 100 { "100+".into() } else { n.to_string() }, unread: 0, badge: None })
        }
        Section::ApiKeys => plain(d.api_keys.data.as_ref()?.len()),
        Section::Sessions => plain(d.sessions.data.as_ref()?.len()),
        Section::Referral => None,
        Section::Bonuses => {
            let list = d.bonuses.data.as_ref()?;
            let ready = list.iter().filter(|b| b.can_activate()).count();
            Some(Count { total: list.len().to_string(), unread: ready, badge: None })
        }
        Section::Tickets => {
            let t = d.tickets.data.as_ref()?;
            Some(Count {
                total: t.open.len().to_string(),
                unread: usize::try_from(t.total_unread).unwrap_or(0),
                badge: None,
            })
        }
        Section::Notifications => {
            let list = d.notifications.data.as_ref()?;
            Some(Count {
                total: list.len().to_string(),
                unread: list.iter().filter(|n| !n.is_read).count(),
                badge: None,
            })
        }
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let p = app.theme().palette();
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(p.bg).fg(p.fg)), area);
    let header_h = if area.height >= 14 { 3 } else { 0 };
    let [header, body, status] =
        Layout::vertical([Constraint::Length(header_h), Constraint::Min(5), Constraint::Length(1)]).areas(area);
    if header_h > 0 {
        draw_header(f, header, app, &p);
    }
    let [side, main] =
        Layout::horizontal([Constraint::Length(sidebar_width(app, area.width)), Constraint::Min(20)]).areas(body);
    draw_sidebar(f, side, app, &p);
    if app.detail.is_some() {
        detail::draw(f, main, app, &p);
    } else {
        content::draw(f, main, app, &p);
    }
    draw_status(f, status, app, &p);
    overlays::draw(f, area, app, &p);
}

fn draw_header(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let sep = || Span::styled("  │  ", Style::new().fg(p.border));
    let mut spans = vec![Span::styled(app.mask(&app.profile), Style::new().fg(p.dim))];
    let acc = &app.data.account;
    match &acc.data {
        Some(a) => {
            let cur = a.currency_code();
            spans.push(sep());
            spans.push(Span::styled(app.mask(&a.display_name()), bold(p.header)));
            spans.push(sep());
            spans.push(Span::styled("Balance ".to_string(), Style::new().fg(p.dim)));
            spans.push(Span::styled(
                app.mask(&money(a.balance, cur)),
                bold(if a.balance < 0.0 { p.error } else { p.fg }),
            ));
            if a.bonus_balance > 0.0 {
                spans.push(Span::styled(
                    format!("  +{} bonus", app.mask(&money(a.bonus_balance, cur))),
                    Style::new().fg(p.dim),
                ));
            }
            if a.status != "active" && !a.status.is_empty() {
                let (st, color) = if a.status == "blocked" { ("blocked", p.error) } else { ("deactivated", p.warning) };
                spans.push(sep());
                spans.push(Span::styled(format!("● account {st}"), bold(color)));
            }
        }
        None if acc.loading => {
            spans.push(sep());
            spans.push(Span::styled(format!("{} loading…", app.spinner()), Style::new().fg(p.dim)));
        }
        None => {
            if let Some(err) = &acc.error {
                spans.push(sep());
                spans.push(Span::styled(util::trunc(err, 80), Style::new().fg(p.error)));
            }
        }
    }
    let block = panel(p, " Aéza ", p.border);
    #[cfg(feature = "demo")]
    let block = if app.cfg.demo {
        block.title_top(Line::styled(" DEMO · not real data ", bold(p.warning)).right_aligned())
    } else {
        block
    };
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(Line::from(spans)), inner);
}

fn sidebar_width(app: &App, total: u16) -> u16 {
    let longest = app.nav_sections().iter().map(|s| util::width(&section_title(s))).max().unwrap_or(10);
    let w = u16::try_from(longest + 14).unwrap_or(30).clamp(24, 36);
    w.min(total / 3).max(18)
}

enum SideRow {
    Header(Group),
    Item(Section),
    Blank,
}

fn sidebar_rows(app: &App) -> Vec<SideRow> {
    let mut rows = Vec::new();
    let mut current = None;
    for s in app.nav_sections() {
        let g = Group::of(&s);
        if current != Some(g) {
            if current.is_some() {
                rows.push(SideRow::Blank);
            }
            if !g.is_leaf() {
                rows.push(SideRow::Header(g));
            }
            current = Some(g);
        }
        rows.push(SideRow::Item(s));
    }
    rows
}

fn draw_sidebar(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let focused = app.focus == Focus::Sidebar;
    let border = if focused { section_color(p, &app.section) } else { p.border };
    let block = panel(p, "", border);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = usize::from(inner.width);
    let mut lines: Vec<Line> = Vec::new();
    let mut sel_line = 0;
    for row in sidebar_rows(app) {
        match row {
            SideRow::Blank => lines.push(Line::raw("")),
            SideRow::Header(g) => {
                lines.push(Line::styled(format!("{} {}", g.icon(app.cfg.icons), g.label()), bold(g.color(p))))
            }
            SideRow::Item(s) => {
                let selected = s == app.section;
                let group = Group::of(&s);
                let color = group.color(p);
                if selected {
                    sel_line = lines.len();
                }
                let count = section_count(app, &s);
                let unread =
                    count.as_ref().filter(|c| c.unread > 0).map(|c| format!(" ●{}", c.unread)).unwrap_or_default();
                let badge = count.as_ref().and_then(|c| c.badge.clone()).unwrap_or_default();
                let total = count.map(|c| c.total).unwrap_or_default();
                let tail = util::width(&unread) + util::width(&total) + util::width(&badge);
                let mut spans = if group.is_leaf() {
                    let room = w.saturating_sub(tail + 3);
                    let label = util::fit(group.label(), room);
                    let name = if selected { bold(color) } else { bold(p.fg) };
                    vec![
                        Span::styled(format!("{} ", group.icon(app.cfg.icons)), bold(color)),
                        Span::styled(format!("{label} "), name),
                    ]
                } else {
                    let room = w.saturating_sub(tail + 5);
                    let label = util::fit(&section_title(&s), room);
                    let (dot, name) = if selected {
                        (Style::new().fg(color), bold(color))
                    } else {
                        (Style::new().fg(p.border), Style::new().fg(p.fg))
                    };
                    vec![Span::raw("  "), Span::styled("● ", dot), Span::styled(format!("{label} "), name)]
                };
                spans.push(Span::styled(total, bold(p.count)));
                spans.push(Span::styled(unread, bold(p.warning)));
                spans.push(Span::styled(badge, bold(p.success)));
                lines.push(Line::from(spans));
            }
        }
    }
    let h = usize::from(inner.height);
    let scroll = (sel_line + 1).saturating_sub(h);
    f.render_widget(Paragraph::new(lines).scroll((u16::try_from(scroll).unwrap_or(0), 0)), inner);
}

fn draw_status(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let group = Group::of(&app.section);
    let mode = group.color(p);
    let mid = p.button_bg;
    let a = |text: String| Span::styled(text, bold(p.chip_fg).bg(mode));
    let b = |text: String| Span::styled(text, Style::new().fg(p.fg).bg(mid));
    let c = |text: String, color: Color| Span::styled(text, Style::new().fg(color));

    let mut left = vec![a(format!(" {} {} ", group.icon(app.cfg.icons), group.label()))];
    if !group.is_leaf() {
        left.push(b(format!(" {} ", section_title(&app.section))));
    }
    let element = match &app.detail {
        _ if app.filter_input => Some(format!("/{}▏", app.filter)),
        Some(d) if !d.title.is_empty() => Some(d.title.clone()),
        None if !app.filter.is_empty() => Some(format!("/{}", app.filter)),
        _ => None,
    };
    if let Some(e) = element {
        left.push(Span::styled(format!(" {} ", util::trunc(&e, 40)), bold(p.fg)));
    }
    if app.cfg.streamer_mode {
        let (text, color) = if app.revealing() { ("REVEAL", p.warning) } else { ("STREAM", p.error) };
        left.push(Span::styled(format!(" ● {text} "), bold(color)));
    }

    let mut right: Vec<Span> = Vec::new();
    if let Some((text, level, _)) = &app.status {
        let color = match level {
            Level::Info => p.accent,
            Level::Ok => p.success,
            Level::Warn => p.warning,
            Level::Error => p.error,
        };
        right.push(c(format!("{text} "), color));
    } else if let Some(left) = app.clipboard_left() {
        right.push(c(format!("⧗ clipboard clears in {left}s "), p.warning));
    } else if app.has_running_tasks() {
        right.push(c(format!("{} tasks running ", app.spinner()), p.accent));
    } else if let Some(t) = app.last_refresh {
        right.push(c(format!("↻ {} ", util::ago(t.elapsed().as_secs())), p.dim));
    }
    if matches!(app.update, UpdateState::Available(_)) {
        right.push(Span::styled(" ⬆ update ", bold(p.success).bg(mid)));
    }
    right.push(b(" ? help ".into()));
    right.push(a(format!(" {} ", chrono::Local::now().format("%H:%M"))));

    let width = |v: &[Span]| v.iter().map(|s| util::width(&s.content)).sum::<usize>();
    let total = usize::from(area.width);
    let fixed_right: usize = width(&right[1.min(right.len())..]);
    if width(&left) + width(&right) > total && !right.is_empty() {
        let room = total.saturating_sub(width(&left) + fixed_right);
        right[0] = Span::styled(util::trunc(&right[0].content, room), right[0].style);
    }
    let rw = u16::try_from(width(&right)).unwrap_or(0).min(area.width);
    let [l, r] = Layout::horizontal([Constraint::Min(0), Constraint::Length(rw)]).areas(area);
    f.render_widget(Paragraph::new(Line::from(left)).style(Style::new().bg(p.bg)), l);
    f.render_widget(Paragraph::new(Line::from(right)).style(Style::new().bg(p.bg)), r);
}
