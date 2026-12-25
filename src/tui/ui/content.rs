use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Cell, Paragraph, Row, StatefulWidget, Table, TableState, Wrap},
};

use super::{bold, panel, section_color, section_title, tone_color};
use crate::{
    api::models::Service,
    tui::{
        app::{App, DomainKind, Focus, Section, Slot},
        detail::ticket_state,
        settings::Setting,
        theme::Palette,
    },
    util::{self, Tone, fmt_date, fmt_dt, fmt_left, money, term_short},
};

pub fn draw(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let focused = app.focus == Focus::Content;
    let n = app.items().len();
    let name = section_title(&app.section);
    let title = match app.section {
        Section::Overview | Section::Settings => format!(" {name} "),
        _ => format!(" {name} ({n}) "),
    };
    let mut block = panel(p, title, if focused { section_color(p, &app.section) } else { p.border });
    if app.filter_input || !app.filter.is_empty() {
        let cursor = if app.filter_input { "▏" } else { "" };
        block = block.title_bottom(Line::styled(format!(" / {}{cursor} ", app.filter), bold(p.warning)));
    }
    let inner = block.inner(area);
    f.render_widget(block, area);
    match app.section.clone() {
        Section::Overview => super::overview::draw(f, inner, app, p),
        Section::Services(_) => services(f, inner, app, p),
        Section::Domains(kind) => domains(f, inner, app, p, kind),
        Section::SshKeys => ssh_keys(f, inner, app, p),
        Section::Finance => finance(f, inner, app, p),
        Section::Tickets => tickets(f, inner, app, p),
        Section::Notifications => notifications(f, inner, app, p),
        Section::ApiKeys => api_keys(f, inner, app, p),
        Section::Sessions => sessions(f, inner, app, p),
        Section::Bonuses => bonuses(f, inner, app, p),
        Section::Referral => referral(f, inner, app, p),
        Section::Settings => settings(f, inner, app, p),
    }
}

fn placeholder<T>(f: &mut Frame, area: Rect, app: &App, p: &Palette, slot: &Slot<T>, empty: bool, text: &str) -> bool {
    let line = match (&slot.data, &slot.error) {
        (Some(_), _) if !empty => return false,
        (None, _) if slot.loading => Line::styled(format!("{} loading…", app.spinner()), Style::new().fg(p.dim)),
        (None, Some(err)) => Line::styled(err.clone(), Style::new().fg(p.error)),
        (None, None) => Line::styled("no data", Style::new().fg(p.dim)),
        (Some(_), _) if !app.filter.is_empty() => Line::styled("nothing found", Style::new().fg(p.dim)),
        (Some(_), _) => Line::styled(text.to_string(), Style::new().fg(p.dim)),
    };
    f.render_widget(Paragraph::new(vec![Line::raw(""), line]).wrap(Wrap { trim: false }), area);
    true
}

fn list_placeholder<T>(f: &mut Frame, area: Rect, app: &App, p: &Palette, slot: &Slot<Vec<T>>, text: &str) -> bool {
    placeholder(f, area, app, p, slot, app.items().is_empty(), text)
}

pub(super) type Col = (String, Style);

pub(super) fn col(text: impl Into<String>, color: Color) -> Col {
    (text.into(), Style::new().fg(color))
}

#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub flex: usize,
    pub name: usize,
    pub drop: &'static [usize],
}

fn needed(header: &[&str], rows: &[Vec<Col>], fit: Fit) -> usize {
    let mut w = natural_widths(header, rows.iter());
    if let Some(x) = w.get_mut(fit.flex) {
        *x = (*x).min(if fit.flex == fit.name { 24 } else { 12 });
    }
    table_width(&w)
}

fn drop_columns(header: &mut Vec<&'static str>, rows: &mut [Vec<Col>], mut fit: Fit, total: usize) -> usize {
    let mut order = fit.drop.to_vec();
    while !order.is_empty() && needed(header, rows, fit) > total {
        let i = order.remove(0);
        header.remove(i);
        rows.iter_mut().for_each(|r| drop(r.remove(i)));
        order.iter_mut().filter(|x| **x > i).for_each(|x| *x -= 1);
        let shift = |x: usize| if x > i { x - 1 } else { x };
        (fit.flex, fit.name) = (shift(if fit.flex == i { fit.name } else { fit.flex }), shift(fit.name));
    }
    fit.flex
}

fn fitted_table(
    f: &mut Frame,
    area: Rect,
    app: &App,
    p: &Palette,
    header: &[&'static str],
    fit: Fit,
    rows: Vec<Vec<Col>>,
) {
    fitted_table_buf(f.buffer_mut(), area, app, p, header, fit, rows);
}

pub(super) fn fitted_table_buf(
    buf: &mut Buffer,
    area: Rect,
    app: &App,
    p: &Palette,
    header: &[&'static str],
    fit: Fit,
    mut rows: Vec<Vec<Col>>,
) {
    let total = usize::from(area.width);
    let mut header = header.to_vec();
    let flex = drop_columns(&mut header, &mut rows, fit, total);
    let widths = column_widths(&header, &rows.iter().collect::<Vec<_>>(), flex, total);
    let constraints: Vec<Constraint> =
        widths.iter().map(|w| Constraint::Length(u16::try_from(*w).unwrap_or(u16::MAX))).collect();
    let rows = rows
        .into_iter()
        .map(|r| {
            Row::new(
                r.into_iter()
                    .zip(&widths)
                    .map(|((text, style), w)| Cell::from(Span::styled(util::trunc(&text, *w), style))),
            )
        })
        .collect();
    table_buf(buf, area, app, p, &header, &constraints, rows);
}

fn natural_widths<'a>(header: &[&str], rows: impl Iterator<Item = &'a Vec<Col>>) -> Vec<usize> {
    let mut w: Vec<usize> = header.iter().map(|h| util::width(h)).collect();
    for r in rows {
        for (x, (text, _)) in w.iter_mut().zip(r) {
            *x = (*x).max(util::width(text));
        }
    }
    w
}

fn table_width(w: &[usize]) -> usize {
    w.iter().sum::<usize>() + 2 * w.len().saturating_sub(1) + 2
}

struct TableGroup {
    title: String,
    header: Vec<&'static str>,
    flex: usize,
    rows: Vec<Vec<Col>>,
}

fn column_widths(header: &[&str], rows: &[&Vec<Col>], flex: usize, total: usize) -> Vec<usize> {
    let mut w = natural_widths(header, rows.iter().copied());
    let used = table_width(&w);
    if let Some(f) = w.get_mut(flex) {
        if used > total {
            *f = f.saturating_sub(used - total).max(6);
        } else {
            *f += total - used;
        }
    }
    w
}

fn grouped_tables(f: &mut Frame, area: Rect, app: &App, p: &Palette, groups: Vec<TableGroup>, shared: bool) {
    let focused = app.focus == Focus::Content;
    let total_rows: usize = groups.iter().map(|g| g.rows.len()).sum();
    let sel = app.selected_in(total_rows);
    let color = section_color(p, &app.section);
    let full = usize::from(area.width);
    let shared_w = shared.then(|| {
        let all: Vec<&Vec<Col>> = groups.iter().flat_map(|g| g.rows.iter()).collect();
        groups.first().map(|g| column_widths(&g.header, &all, g.flex, full)).unwrap_or_default()
    });
    let mut lines: Vec<Line> = Vec::new();
    let mut sel_line = 0;
    let mut idx = 0;
    for g in groups.iter().filter(|g| !g.rows.is_empty()) {
        if !lines.is_empty() {
            lines.push(Line::raw(""));
        }
        let widths = shared_w
            .clone()
            .unwrap_or_else(|| column_widths(&g.header, &g.rows.iter().collect::<Vec<_>>(), g.flex, full));
        lines.push(Line::from(vec![
            Span::styled(g.title.clone(), bold(color)),
            Span::styled(format!(" {}", g.rows.len()), bold(p.count)),
        ]));
        let head: Vec<String> = g.header.iter().zip(&widths).map(|(h, w)| util::fit(h, *w)).collect();
        lines.push(Line::styled(format!("  {}", head.join("  ")), bold(p.header)));
        for row in &g.rows {
            let here = idx == sel;
            if here {
                sel_line = lines.len();
            }
            let mut spans = vec![Span::styled(if here && focused { "▸ " } else { "  " }, Style::new().fg(p.accent))];
            for (i, ((text, style), w)) in row.iter().zip(&widths).enumerate() {
                let mut st = *style;
                if here {
                    st = if focused {
                        st.bg(p.button_bg).add_modifier(Modifier::BOLD)
                    } else {
                        st.add_modifier(Modifier::BOLD)
                    };
                }
                if i > 0 {
                    spans.push(Span::styled(
                        "  ",
                        if here && focused { Style::new().bg(p.button_bg) } else { Style::new() },
                    ));
                }
                spans.push(Span::styled(util::fit(text, *w), st));
            }
            lines.push(Line::from(spans));
            idx += 1;
        }
    }
    let h = usize::from(area.height);
    let scroll = (sel_line + 1).saturating_sub(h);
    f.render_widget(Paragraph::new(lines).scroll((u16::try_from(scroll).unwrap_or(0), 0)), area);
}

fn services(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.services, "No services yet") {
        return;
    }
    let cur = app.currency();
    let section = app.section.clone();
    let all = matches!(section, Section::Services(None));
    let list = app.services_in(&section);
    let build = |short: bool, dots: bool| -> Vec<Vec<Col>> {
        list.iter()
            .map(|s| {
                let (st, tone) = util::service_status(&s.status);
                let mut state = if let Some(t) = s.active_task() {
                    col(format!("{} {}", app.spinner(), t.title()), p.accent)
                } else if s.abuse_text().is_some() {
                    col("⚠ abuse", p.error)
                } else {
                    col(format!("● {st}"), tone_color(p, tone))
                };
                if dots {
                    state.0 = state.0.chars().take(1).collect();
                }
                vec![
                    col(format!("#{}", s.id), p.dim),
                    (s.title(), bold(p.fg)),
                    state,
                    col(app.mask(&s.ip), p.fg),
                    col(s.product_title(), p.fg),
                    col(s.location_code.as_deref().unwrap_or_default().to_uppercase(), p.dim),
                    col(format!("{}/{}", app.mask(&money(s.price, &cur)), term_short(&s.payment_term)), p.dim),
                    paid_until(s, short, s.auto_prolong && !dots, p),
                ]
            })
            .collect()
    };
    let total = usize::from(area.width);
    let full = vec!["ID", "Name", "Status", "IP", "Plan", "Loc", "Price", "Paid until"];
    let fit = Fit { flex: 1, name: 1, drop: &[5, 0, 6, 4] };
    let mut header = full.clone();
    let mut rows = build(false, false);
    let mut flex = 1;
    if needed(&header, &rows, fit) > total {
        rows = build(true, false);
        flex = drop_columns(&mut header, &mut rows, fit, total);
        if needed(&header, &rows, Fit { flex, name: flex, drop: &[] }) > total {
            header = full;
            header[2] = "";
            rows = build(true, true);
            flex = drop_columns(&mut header, &mut rows, fit, total);
        }
    }
    if !all {
        fitted_table(f, area, app, p, &header, Fit { flex, name: flex, drop: &[] }, rows);
        return;
    }
    let mut keys: Vec<&str> = util::SERVICE_CATEGORIES.iter().map(|(k, _)| *k).collect();
    keys.push(util::OTHER);
    let mut rows: Vec<(&str, Vec<Col>)> = list.iter().map(|s| app.category(s)).zip(rows).collect();
    let groups = keys
        .into_iter()
        .map(|k| {
            let (hit, rest): (Vec<_>, Vec<_>) = rows.drain(..).partition(|(c, _)| *c == k);
            rows = rest;
            TableGroup {
                title: util::category_label(k).into(),
                header: header.clone(),
                flex,
                rows: hit.into_iter().map(|(_, r)| r).collect(),
            }
        })
        .collect();
    grouped_tables(f, area, app, p, groups, true);
}

fn paid_until(s: &Service, short: bool, mark: bool, p: &Palette) -> Col {
    if s.expires_at.is_empty() {
        return col("—", p.dim);
    }
    let left = if short { String::new() } else { format!(" · {}", fmt_left(&s.expires_at)) };
    let auto = if mark { " ↻" } else { "" };
    col(format!("{}{left}{auto}", fmt_date(&s.expires_at)), tone_color(p, util::expiry_tone(&s.expires_at, Tone::Dim)))
}

fn domains(f: &mut Frame, area: Rect, app: &mut App, p: &Palette, kind: DomainKind) {
    match kind {
        DomainKind::All => all_domains(f, area, app, p),
        DomainKind::Purchased => purchased_domains(f, area, app, p),
        DomainKind::Added => added_domains(f, area, app, p),
    }
}

fn all_domains(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let empty = app.items().is_empty();
    let blocked = if app.data.services.data.is_none() && app.data.domains.data.is_some() {
        placeholder(f, area, app, p, &app.data.domains, empty, "No domains yet")
    } else {
        placeholder(f, area, app, p, &app.data.services, empty, "No domains yet")
    };
    if blocked {
        return;
    }
    let (header, rows) = purchased_rows(app, p, usize::from(area.width));
    let groups = vec![
        TableGroup { title: "Purchased".into(), header, flex: 0, rows },
        TableGroup {
            title: "Added".into(),
            header: vec!["Domain", "Status", "Nameservers", "Added"],
            flex: 2,
            rows: added_rows(app, p),
        },
    ];
    grouped_tables(f, area, app, p, groups, false);
}

fn purchased_rows(app: &App, p: &Palette, total: usize) -> (Vec<&'static str>, Vec<Vec<Col>>) {
    let cur = app.currency();
    let list = app.purchased_domains();
    let build = |short: bool| -> Vec<Vec<Col>> {
        list.iter()
            .map(|s| {
                let (st, tone) = util::service_status(&s.status);
                vec![
                    (app.mask(&s.title()), bold(p.fg)),
                    col(format!("● {st}"), tone_color(p, tone)),
                    paid_until(s, short, false, p),
                    col(if s.auto_prolong { "on" } else { "off" }, if s.auto_prolong { p.success } else { p.warning }),
                    col(format!("{}/{}", app.mask(&money(s.price, &cur)), term_short(&s.payment_term)), p.dim),
                ]
            })
            .collect()
    };
    let mut header = vec!["Domain", "Status", "Paid until", "Auto-renewal", "Price"];
    let fit = Fit { flex: 0, name: 0, drop: &[3, 4] };
    let mut rows = build(false);
    if needed(&header, &rows, fit) > total {
        rows = build(true);
        drop_columns(&mut header, &mut rows, fit, total);
    }
    (header, rows)
}

fn added_rows(app: &App, p: &Palette) -> Vec<Vec<Col>> {
    app.data
        .domains
        .list()
        .iter()
        .filter(|d| app.matches(&[&d.name]))
        .map(|d| {
            let (st, tone) = util::domain_status(&d.status);
            let ns = if d.observed_nameservers.is_empty() { "—".into() } else { d.observed_nameservers.join(", ") };
            vec![
                (app.mask(&d.name), bold(p.fg)),
                col(format!("● {st}"), tone_color(p, tone)),
                col(ns, p.dim),
                col(fmt_date(&d.created_at), p.dim),
            ]
        })
        .collect()
}

fn purchased_domains(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let empty = "No domains bought through Aéza";
    if placeholder(f, area, app, p, &app.data.services, app.items().is_empty(), empty) {
        return;
    }
    let (header, rows) = purchased_rows(app, p, usize::from(area.width));
    fitted_table(f, area, app, p, &header, Fit { flex: 0, name: 0, drop: &[] }, rows);
}

fn added_domains(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.domains, "No domains added for DNS hosting") {
        return;
    }
    let rows = added_rows(app, p);
    fitted_table(
        f,
        area,
        app,
        p,
        &["Domain", "Status", "Nameservers", "Added"],
        Fit { flex: 2, name: 0, drop: &[] },
        rows,
    );
}

fn ssh_keys(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.ssh_keys, "No keys — press n to add") {
        return;
    }
    let rows = app
        .data
        .ssh_keys
        .list()
        .iter()
        .filter(|k| app.matches(&[&k.name, &k.public_key]))
        .map(|k| {
            let mut parts = k.public_key.split_whitespace();
            let kind = parts.next().unwrap_or_default().to_string();
            let body: Vec<char> = parts.next().unwrap_or_default().chars().collect();
            let tail: String = body[body.len().saturating_sub(16)..].iter().collect();
            vec![
                (k.name.clone(), bold(p.fg)),
                col(kind, p.accent),
                col(format!("…{}", app.mask(&tail)), p.dim),
                col(if k.auto_assign { "yes" } else { "—" }, if k.auto_assign { p.success } else { p.dim }),
                col(fmt_date(&k.created_at), p.dim),
            ]
        })
        .collect();
    fitted_table(
        f,
        area,
        app,
        p,
        &["Name", "Type", "Key", "New servers", "Added"],
        Fit { flex: 0, name: 0, drop: &[2, 1, 3] },
        rows,
    );
}

fn table(
    f: &mut Frame,
    area: Rect,
    app: &App,
    p: &Palette,
    header: &[&str],
    widths: &[Constraint],
    rows: Vec<Row<'static>>,
) {
    table_buf(f.buffer_mut(), area, app, p, header, widths, rows);
}

fn table_buf(
    buf: &mut Buffer,
    area: Rect,
    app: &App,
    p: &Palette,
    header: &[&str],
    widths: &[Constraint],
    rows: Vec<Row<'static>>,
) {
    let focused = app.focus == Focus::Content;
    let head = Row::new(header.iter().map(|h| Cell::from(h.to_string()))).style(bold(p.header));
    let highlight = if focused {
        Style::new().bg(p.button_bg).add_modifier(Modifier::BOLD)
    } else {
        Style::new().add_modifier(Modifier::BOLD)
    };
    let n = rows.len();
    let t = Table::new(rows, widths.to_vec())
        .header(head)
        .column_spacing(2)
        .row_highlight_style(highlight)
        .highlight_symbol(if focused { "▸ " } else { "  " })
        .highlight_spacing(ratatui::widgets::HighlightSpacing::Always);
    let mut st = TableState::default().with_selected(Some(app.selected_in(n)));
    StatefulWidget::render(t, area, buf, &mut st);
}

fn cell(text: impl Into<String>, color: Color) -> Cell<'static> {
    Cell::from(Span::styled(text.into(), Style::new().fg(color)))
}

fn limit_lines(app: &App, p: &Palette) -> Vec<Line<'static>> {
    let list = app.data.limits.list();
    if list.is_empty() {
        return Vec::new();
    }
    let name_w = list.iter().map(|l| util::width(&l.name)).max().unwrap_or(0).min(32);
    let mut lines = vec![Line::styled("Order limits", bold(p.accent))];
    for l in list {
        let (total, full) =
            if l.available < 0 { ("∞".to_string(), false) } else { (l.available.to_string(), l.used >= l.available) };
        let terms: Vec<&str> = l.payment_terms.iter().map(|t| util::term_label(t)).collect();
        lines.push(Line::from(vec![
            Span::styled(format!("  {}  ", util::fit(&l.name, name_w)), Style::new().fg(p.fg)),
            Span::styled(
                format!("{} / {total} used", l.used),
                Style::new().fg(if full { p.warning } else { p.success }),
            ),
            Span::styled(
                if terms.is_empty() { String::new() } else { format!("  {}", terms.join(", ")) },
                Style::new().fg(p.dim),
            ),
        ]));
    }
    lines.push(Line::raw(""));
    lines
}

fn autopay_line(app: &App, p: &Palette) -> Vec<Line<'static>> {
    let cur = app.currency();
    let mut lines = vec![Line::from(vec![
        Span::styled("n", bold(p.accent)),
        Span::styled(" top up   ", Style::new().fg(p.dim)),
        Span::styled("a", bold(p.accent)),
        Span::styled(" auto top-up, cards, order", Style::new().fg(p.dim)),
    ])];
    if let Some(a) = app.data.autopay.data.as_ref().filter(|a| a.available) {
        let (text, color) = match &a.config {
            Some(c) => {
                let method = a.methods.iter().find(|m| m.id == c.payment_method_id).map(|m| m.title());
                let text = format!(
                    "on · below {} charge {} from {}",
                    money(c.balance_amount_threshold, &cur),
                    money(c.payment_amount, &cur),
                    method.unwrap_or_else(|| "?".into())
                );
                (app.mask(&text), p.success)
            }
            None => ("off".to_string(), p.dim),
        };
        lines.push(Line::from(vec![
            Span::styled("Auto top-up  ", bold(p.accent)),
            Span::styled(text, Style::new().fg(color)),
        ]));
    }
    lines.push(Line::raw(""));
    lines
}

fn finance(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let mut limits = autopay_line(app, p);
    limits.extend(limit_lines(app, p));
    let area = if limits.is_empty() {
        area
    } else {
        let [top, rest] =
            Layout::vertical([Constraint::Length(u16::try_from(limits.len()).unwrap_or(u16::MAX)), Constraint::Min(0)])
                .areas(area);
        f.render_widget(Paragraph::new(limits), top);
        rest
    };
    if list_placeholder(f, area, app, p, &app.data.transactions, "No transactions") {
        return;
    }
    let cur = app.currency();
    let rows = app
        .data
        .transactions
        .list()
        .iter()
        .filter(|t| app.matches(&[util::transaction_type(&t.kind), &t.id.to_string()]))
        .map(|t| {
            let (st, tone) = util::transaction_status(&t.status);
            let at = if t.performed_at.is_empty() { &t.created_at } else { &t.performed_at };
            vec![
                col(fmt_dt(at), p.dim),
                col(util::transaction_type(&t.kind), p.fg),
                col(app.mask(&money(t.amount, &cur)), if t.amount < 0.0 { p.fg } else { p.success }),
                col(st, tone_color(p, tone)),
                col(t.service_id.map(|s| format!("#{s}")).unwrap_or_default(), p.dim),
            ]
        })
        .collect();
    fitted_table(
        f,
        area,
        app,
        p,
        &["Date", "Type", "Amount", "Status", "Service"],
        Fit { flex: 4, name: 2, drop: &[3, 4] },
        rows,
    );
}

fn tickets(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let area = match app.data.support_time.data.flatten().filter(|s| *s > 0.0) {
        Some(secs) => {
            let [top, rest] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(area);
            let line = Line::from(vec![
                Span::styled("Support replies in ", Style::new().fg(p.dim)),
                Span::styled(format!("~{}", util::duration_short(secs)), bold(p.success)),
                Span::styled(" on average (last 7 days)", Style::new().fg(p.dim)),
            ]);
            f.render_widget(Paragraph::new(line), top);
            rest
        }
        None => area,
    };
    let list = app.ticket_rows();
    let empty = "No tickets — press n to create";
    if placeholder(f, area, app, p, &app.data.tickets, list.is_empty(), empty) {
        return;
    }
    let rows = list
        .iter()
        .map(|(t, state)| {
            let (st, tone) = ticket_state(*state);
            let unread = if t.unread_count > 0 { format!("● {}", t.unread_count) } else { String::new() };
            let name = if t.is_abuse { format!("⚠ {}", t.name) } else { t.name.clone() };
            Row::new(vec![
                cell(format!("#{}", t.id), p.dim),
                cell(name, if t.is_abuse { p.error } else { p.fg }),
                cell(st, tone_color(p, tone)),
                cell(unread, p.warning),
            ])
        })
        .collect();
    table(
        f,
        area,
        app,
        p,
        &["ID", "Subject", "Status", "New"],
        &[Constraint::Length(9), Constraint::Fill(1), Constraint::Length(9), Constraint::Length(6)],
        rows,
    );
}

fn notifications(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.notifications, "No notifications") {
        return;
    }
    let rows = app
        .data
        .notifications
        .list()
        .iter()
        .filter(|n| app.matches(&[&n.text]))
        .map(|n| {
            let text = util::strip_html(&n.text).replace('\n', " ");
            Row::new(vec![
                cell(if n.is_read { "○" } else { "●" }, if n.is_read { p.dim } else { p.warning }),
                cell(fmt_dt(&n.created_at), p.dim),
                cell(text, if n.is_read { p.dim } else { p.fg }),
            ])
        })
        .collect();
    table(
        f,
        area,
        app,
        p,
        &["", "Date", "Text"],
        &[Constraint::Length(1), Constraint::Length(17), Constraint::Fill(1)],
        rows,
    );
}

fn api_keys(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.api_keys, "No keys") {
        return;
    }
    let rows = app
        .data
        .api_keys
        .list()
        .iter()
        .filter(|k| app.matches(&[&k.name]))
        .map(|k| {
            let allowed = if k.ips.is_empty() { "any IP".to_string() } else { app.mask(&k.ips.join(", ")) };
            vec![
                col(k.name.clone(), p.fg),
                col(if k.is_active { "active" } else { "disabled" }, if k.is_active { p.success } else { p.dim }),
                col(k.last_used_at.as_deref().map_or_else(|| "—".into(), fmt_dt), p.dim),
                col(app.mask(k.last_ip.as_deref().unwrap_or_default()), p.dim),
                col(allowed, p.dim),
            ]
        })
        .collect();
    fitted_table(
        f,
        area,
        app,
        p,
        &["Name", "Status", "Last used", "From IP", "Allowed"],
        Fit { flex: 4, name: 0, drop: &[3, 4] },
        rows,
    );
}

fn sessions(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.sessions, "No sessions") {
        return;
    }
    let rows = app
        .data
        .sessions
        .list()
        .iter()
        .filter(|s| app.matches(&[&s.ip, &s.agent]))
        .map(|s| {
            vec![
                col(if s.is_current { "●" } else { " " }, p.success),
                col(app.mask(&s.ip), p.fg),
                col(fmt_dt(&s.created_at), p.dim),
                col(s.agent.clone(), p.dim),
            ]
        })
        .collect();
    fitted_table(f, area, app, p, &["", "IP", "Signed in", "Agent"], Fit { flex: 3, name: 1, drop: &[3] }, rows);
}

fn referral(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let Some(r) = app.data.referral.data.clone() else {
        placeholder(f, area, app, p, &app.data.referral, true, "");
        return;
    };
    let cur = app.currency();
    let key = |k: &str| Span::styled(util::fit(k, 16), Style::new().fg(p.accent));
    let val = |v: String, c: Color| Span::styled(v, Style::new().fg(c));
    let pct = |v: f64| format!("{}%", util::num((v * 100.0 * 10.0).round() / 10.0));
    let mut lines = Vec::new();
    if let Some(link) = r.link(app.site().host()) {
        lines.push(Line::from(vec![key("Link"), val(app.mask(&link), p.fg), val("  y — copy".into(), p.dim)]));
    }
    if let Some(v) = r.program.percent {
        lines.push(Line::from(vec![key("Reward"), val(pct(v), p.success)]));
    }
    if !r.tiers.is_empty() {
        let tiers: Vec<String> =
            r.tiers.iter().map(|(vol, pc)| format!("{} from {}", pct(*pc), app.mask(&money(*vol, &cur)))).collect();
        lines.push(Line::from(vec![key("Tiers"), val(tiers.join(" · "), p.dim)]));
    }
    let t = &r.program.total;
    lines.push(Line::from(vec![
        key("Referrals"),
        val(format!("{} signed up · {} active", t.registrations, t.active_referrals), p.fg),
    ]));
    lines.push(Line::from(vec![
        key("Earned"),
        val(app.mask(&money(t.earned, &cur)), p.success),
        val(format!("  last 30 days {}", app.mask(&money(r.program.monthly_earned, &cur))), p.fg),
    ]));
    if t.pending_reward > 0.0 {
        lines.push(Line::from(vec![key("Pending"), val(app.mask(&money(t.pending_reward, &cur)), p.warning)]));
    }
    if let Some(a) = app.data.account.data.as_ref().filter(|a| a.withdraw_balance > 0.0) {
        lines.push(Line::from(vec![
            key("To withdraw"),
            val(app.mask(&money(a.withdraw_balance, &cur)), p.success),
            val("  a — withdraw".into(), p.dim),
        ]));
    }
    for (i, w) in r.withdrawals.iter().take(3).enumerate() {
        let (st, tone) = util::withdraw_status(&w.status);
        let reason = if w.reason.is_empty() { String::new() } else { format!(" · {}", w.reason) };
        lines.push(Line::from(vec![
            key(if i == 0 { "Withdrawals" } else { "" }),
            val(format!("{}  ", fmt_dt(&w.created_at)), p.dim),
            val(app.mask(&money(w.amount, &cur)), p.fg),
            val(format!("  {}  ", w.method), p.dim),
            val(format!("{st}{reason}"), tone_color(p, tone)),
        ]));
    }
    if r.daily.iter().any(|v| *v > 0.0) && !app.hiding() {
        let width = usize::from(area.width).saturating_sub(18).clamp(10, 62);
        let top = r.daily.iter().copied().fold(0.0, f64::max);
        lines.push(Line::raw(""));
        lines.push(Line::from(vec![key("Earned, 30 days"), val(format!("max {}", money(top, &cur)), p.dim)]));
        for row in util::braille_chart(&r.daily, width, 3, top) {
            lines.push(Line::from(vec![Span::raw(" ".repeat(16)), val(row, p.success)]));
        }
    }
    lines.push(Line::raw(""));
    let head = u16::try_from(lines.len()).unwrap_or(u16::MAX).min(area.height);
    let [top, rest] = Layout::vertical([Constraint::Length(head), Constraint::Min(0)]).areas(area);
    f.render_widget(Paragraph::new(lines), top);
    if r.history.is_empty() {
        f.render_widget(Paragraph::new(Line::styled("No referral operations yet", Style::new().fg(p.dim))), rest);
        return;
    }
    let rows = r
        .history
        .iter()
        .filter(|x| app.matches(&[&x.email, &x.action]))
        .map(|x| {
            vec![
                col(fmt_dt(&x.created_at), p.dim),
                col(util::referral_action(&x.action), p.fg),
                col(app.mask(&x.email), p.fg),
                col(app.mask(&money(x.earned, &cur)), p.success),
                col(x.target_id.clone(), p.dim),
            ]
        })
        .collect();
    fitted_table(
        f,
        rest,
        app,
        p,
        &["Date", "Event", "Referral", "Earned", "Target"],
        Fit { flex: 4, name: 2, drop: &[4, 1] },
        rows,
    );
}

fn bonuses(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    if list_placeholder(f, area, app, p, &app.data.bonuses, "No bonuses · n — use a promo code") {
        return;
    }
    let cur = app.currency();
    let rows = app
        .data
        .bonuses
        .list()
        .iter()
        .filter(|b| app.matches(&[&util::bonus_title(&b.type_slug)]))
        .map(|b| {
            let (st, tone) = util::bonus_state(b);
            vec![
                col(util::bonus_title(&b.type_slug), p.fg),
                col(util::bonus_text(b, &cur), p.fg),
                col(util::bonus_validity(b), p.dim),
                col(st, tone_color(p, tone)),
            ]
        })
        .collect();
    fitted_table(f, area, app, p, &["Bonus", "What", "Valid", "Status"], Fit { flex: 1, name: 0, drop: &[2] }, rows);
}

fn settings(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let focused = app.focus == Focus::Content;
    let sel = app.selected_in(Setting::ALL.len());
    let label_w = Setting::ALL.iter().map(|s| util::width(s.label())).max().unwrap_or(16) + 2;
    let value_w = usize::from(area.width).saturating_sub(label_w + 4);
    let mut lines: Vec<Line> = Vec::new();
    let mut sel_line = 0;
    let mut group = None;
    for (i, s) in Setting::ALL.iter().enumerate() {
        if group != Some(s.group()) {
            if group.is_some() {
                lines.push(Line::raw(""));
            }
            group = Some(s.group());
            lines.push(Line::styled(s.group().label(), bold(p.header)));
        }
        let here = i == sel;
        if here {
            sel_line = lines.len();
        }
        let color = match s {
            Setting::Update => p.success,
            s if s.is_info() => p.dim,
            _ => p.fg,
        };
        let mut value = Style::new().fg(color);
        if here && focused {
            value = value.bg(p.button_bg).add_modifier(Modifier::BOLD);
        }
        lines.push(Line::from(vec![
            Span::styled(if here && focused { "▸ " } else { "  " }, Style::new().fg(p.accent)),
            Span::styled(util::pad(s.label(), label_w), Style::new().fg(if here { p.fg } else { p.dim })),
            Span::styled(util::trunc(&s.value(app), value_w), value),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("Enter — change or copy", Style::new().fg(p.dim)));
    let h = usize::from(area.height);
    let scroll = (sel_line + 2).saturating_sub(h);
    f.render_widget(Paragraph::new(lines).scroll((u16::try_from(scroll).unwrap_or(0), 0)), area);
}
