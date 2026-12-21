use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap},
};

use super::{centered, panel};
use crate::{
    tui::{
        actions::FormKind,
        app::{App, Confirm, Info, Level, Menu, Overlay, PaletteState},
        forms::{FieldKind, Form},
        keys::REVEAL_KEY,
        theme::Palette,
    },
    util,
};

pub fn draw(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    match &app.overlay {
        None => {}
        Some(Overlay::Help) => help(f, area, app, p),
        Some(Overlay::Log) => log(f, area, app, p),
        Some(Overlay::Confirm(c)) => confirm(f, area, c, p),
        Some(Overlay::Form(form)) => form_view(f, area, form, p),
        Some(Overlay::Menu(m)) => menu(f, area, m, p),
        Some(Overlay::Info(i)) => info(f, area, app, i, p),
        Some(Overlay::Palette(pl)) => palette(f, area, pl, p),
        Some(Overlay::Loading(text, _)) => {
            let r = centered(area, u16::try_from(util::width(text) + 8).unwrap_or(40), 3);
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(format!(" {} ", app.spinner()), Style::new().fg(p.accent)),
                    Span::styled(text.clone(), Style::new().fg(p.fg)),
                ]))
                .block(panel(p, "", p.accent))
                .style(Style::new().bg(p.bg)),
                r,
            );
        }
    }
}

fn frame_block<'a>(f: &mut Frame, r: Rect, p: &Palette, title: impl Into<Line<'a>>, danger: bool) -> Rect {
    f.render_widget(Clear, r);
    let title: Line<'a> = title.into();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(if danger { p.error } else { p.accent }))
        .title(title.style(Style::new().fg(if danger { p.error } else { p.title }).add_modifier(Modifier::BOLD)))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(p.bg).fg(p.fg));
    let inner = block.inner(r);
    f.render_widget(block, r);
    inner
}

fn hint_line(p: &Palette, pairs: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (k, d) in pairs {
        spans.push(Span::styled(format!(" {k} "), Style::new().fg(p.accent).add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(format!("{d}  "), Style::new().fg(p.dim)));
    }
    Line::from(spans)
}

fn help(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let mode = app.cfg.keys;
    let (ud, lr, ends) = match (mode.arrows(), mode.vim()) {
        (true, true) => ("↑↓ / j k", "←→ / h l", "Home End / g G"),
        (true, false) => ("↑↓", "←→", "Home End"),
        _ => ("j k", "h l", "g G"),
    };
    let reveal = REVEAL_KEY.to_string();
    let rows: Vec<(&str, &str)> = vec![
        ("Navigation", ""),
        (ud, "up / down"),
        (lr, "across columns and panes"),
        (ends, "first / last"),
        ("PgUp PgDn", "page"),
        ("Tab", "sidebar ↔ list"),
        ("Enter", "open / run"),
        ("Esc", "back"),
        ("", ""),
        ("Actions", ""),
        ("a", "actions menu (service, Billing, Referral)"),
        ("n", "create: service, top-up, SSH/API key, domain, ticket, record"),
        ("d", "delete key or domain, close session"),
        ("y", "copy (secrets are wiped from clipboard)"),
        ("s", "show/hide secrets in details"),
        (reveal.as_str(), "hold — reveal hidden data (streamer mode)"),
        ("R", "mark all notifications read"),
        ("P", "renew everything expiring (Overview)"),
        ("/", "filter the list"),
        ("Ctrl+K", "command palette"),
        ("r", "refresh data"),
        ("t", "cycle theme"),
        ("L", "event log"),
        ("?", "this help"),
        ("q", "quit (asks first, see Settings)"),
        ("Ctrl+C", "quit at once"),
        ("", ""),
        ("Forms", ""),
        ("Tab / Shift+Tab", "next / previous field"),
        ("←→ / space", "choose option, toggle"),
        ("Ctrl+S", "submit"),
        ("Ctrl+G / Ctrl+R", "generate / reveal password"),
    ];
    let r = centered(area, 78, u16::try_from(rows.len() + 2).unwrap_or(24));
    let inner = frame_block(f, r, p, " Keys ", false);
    let lines: Vec<Line> = rows
        .into_iter()
        .map(|(k, d)| {
            if d.is_empty() {
                return Line::styled(k.to_string(), Style::new().fg(p.header).add_modifier(Modifier::BOLD));
            }
            Line::from(vec![
                Span::styled(util::pad(k, 18), Style::new().fg(p.accent).add_modifier(Modifier::BOLD)),
                Span::styled(d, Style::new().fg(p.fg)),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}

fn log(f: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let r = centered(area, area.width.saturating_sub(10).min(110), area.height.saturating_sub(6));
    let inner = frame_block(f, r, p, " Event log ", false);
    let h = usize::from(inner.height);
    let lines: Vec<Line> = app
        .log
        .iter()
        .rev()
        .take(h)
        .map(|e| {
            let color = match e.level {
                Level::Info => p.accent,
                Level::Ok => p.success,
                Level::Warn => p.warning,
                Level::Error => p.error,
            };
            Line::from(vec![
                Span::styled(format!("{} ", e.at.format("%H:%M:%S")), Style::new().fg(p.dim)),
                Span::styled(e.text.clone(), Style::new().fg(color)),
            ])
        })
        .collect();
    let lines = if lines.is_empty() { vec![Line::styled("empty", Style::new().fg(p.dim))] } else { lines };
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn confirm(f: &mut Frame, area: Rect, c: &Confirm, p: &Palette) {
    let mut lines: Vec<Line> = vec![Line::raw("")];
    for l in &c.lines {
        lines.push(Line::styled(l.clone(), Style::new().fg(p.fg)));
    }
    lines.push(Line::raw(""));
    if let Some(t) = &c.typed {
        lines.push(Line::from(vec![
            Span::styled("To confirm, type ".to_string(), Style::new().fg(p.dim)),
            Span::styled(t.clone(), Style::new().fg(p.warning).add_modifier(Modifier::BOLD)),
        ]));
        let ok = c.input.trim() == t.trim();
        lines.push(Line::from(vec![Span::styled(
            format!(" {}▏", c.input),
            Style::new().bg(p.button_bg).fg(if ok { p.success } else { p.fg }),
        )]));
        lines.push(Line::raw(""));
        lines.push(hint_line(p, &[("Enter", "confirm"), ("Esc", "cancel")]));
    } else {
        lines.push(hint_line(p, &[("y", "yes"), ("n / Esc", "no")]));
    }
    let w = c.lines.iter().map(|l| util::width(l)).max().unwrap_or(30).max(util::width(&c.title)).max(46) + 6;
    let r = centered(area, u16::try_from(w).unwrap_or(70).min(90), u16::try_from(lines.len() + 2).unwrap_or(12));
    let inner = frame_block(f, r, p, format!(" {} ", c.title), c.danger);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn form_view(f: &mut Frame, area: Rect, form: &Form<FormKind>, p: &Palette) {
    let w: u16 = 74.min(area.width.saturating_sub(4));
    let inner_w = usize::from(w.saturating_sub(4));
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor_line = 0;
    for (i, field) in form.fields.iter().enumerate() {
        let active = i == form.cursor;
        if active {
            cursor_line = lines.len();
        }
        let req = if field.required { " *" } else { "" };
        lines.push(Line::from(vec![
            Span::styled(if active { "▸ " } else { "  " }, Style::new().fg(p.accent)),
            Span::styled(
                format!("{}{req}", field.label),
                Style::new().fg(if active { p.title } else { p.dim }).add_modifier(Modifier::BOLD),
            ),
        ]));
        let input_style = Style::new().bg(p.button_bg).fg(p.fg);
        let caret = if active { "▏" } else { "" };
        match field.kind {
            FieldKind::Text | FieldKind::Number | FieldKind::Secret => {
                let shown = if field.kind == FieldKind::Secret && !field.reveal {
                    "•".repeat(field.value.chars().count())
                } else {
                    field.value.clone()
                };
                let room = inner_w.saturating_sub(3);
                let tail: String = if util::width(&shown) > room {
                    let chars: Vec<char> = shown.chars().collect();
                    format!(
                        "…{}",
                        chars[chars.len().saturating_sub(room.saturating_sub(1))..].iter().collect::<String>()
                    )
                } else {
                    shown
                };
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(util::pad(&format!("{tail}{caret}"), room), input_style),
                ]));
            }
            FieldKind::Area => {
                let mut wrapped = util::wrap(&format!("{}{caret}", field.value), inner_w.saturating_sub(3));
                let h = usize::from(field.body_height());
                if wrapped.len() > h {
                    wrapped.drain(..wrapped.len() - h);
                }
                wrapped.resize(h, String::new());
                for l in wrapped {
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(util::pad(&l, inner_w.saturating_sub(3)), input_style),
                    ]));
                }
            }
            FieldKind::Select => {
                let label = field.options.get(field.idx).map_or("—", |o| o.label.as_str());
                let count = if field.options.len() > 1 {
                    format!("  {}/{}", field.idx + 1, field.options.len())
                } else {
                    String::new()
                };
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(" ◀ ", Style::new().fg(if active { p.accent } else { p.dim })),
                    Span::styled(
                        util::trunc(label, inner_w.saturating_sub(16)),
                        input_style.add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" ▶", Style::new().fg(if active { p.accent } else { p.dim })),
                    Span::styled(count, Style::new().fg(p.dim)),
                ]));
            }
            FieldKind::Toggle => {
                let on = field.on();
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        if on { "[x] yes".to_string() } else { "[ ] no".to_string() },
                        Style::new().fg(if on { p.success } else { p.dim }),
                    ),
                ]));
            }
            FieldKind::Checks => {
                let h = usize::from(field.body_height());
                let start = field.sub.saturating_sub(h - 1).min(field.options.len().saturating_sub(h));
                for (j, (o, c)) in field.options.iter().zip(&field.checks).enumerate().skip(start).take(h) {
                    let here = active && j == field.sub;
                    let mut st = Style::new().fg(if *c { p.success } else { p.fg });
                    if here {
                        st = st.bg(p.button_bg).add_modifier(Modifier::BOLD);
                    }
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(
                            format!(
                                "{} {}",
                                if *c { "[x]" } else { "[ ]" },
                                util::trunc(&o.label, inner_w.saturating_sub(8))
                            ),
                            st,
                        ),
                    ]));
                }
            }
        }
        if let Some(h) = &field.hint
            && active
        {
            lines.push(Line::styled(format!("  {}", util::trunc(h, inner_w)), Style::new().fg(p.dim)));
        }
        lines.push(Line::raw(""));
    }
    if let Some(err) = &form.error {
        lines.push(Line::styled(format!("✗ {err}"), Style::new().fg(p.error).add_modifier(Modifier::BOLD)));
    }
    lines.push(hint_line(p, &[("Ctrl+S", form.submit_label.as_str()), ("Tab", "field"), ("Esc", "cancel")]));

    let max_h = area.height.saturating_sub(2);
    let h = u16::try_from(lines.len() + 2).unwrap_or(max_h).min(max_h);
    let r = centered(area, w, h);
    let inner = frame_block(f, r, p, format!(" {} ", form.title), false);
    let vis = usize::from(inner.height);
    let scroll = (cursor_line + 6).saturating_sub(vis);
    let scroll = scroll.min(lines.len().saturating_sub(vis));
    f.render_widget(Paragraph::new(lines).scroll((u16::try_from(scroll).unwrap_or(0), 0)), inner);
}

fn menu(f: &mut Frame, area: Rect, m: &Menu, p: &Palette) {
    let w = m.items.iter().map(|(l, _)| util::width(l)).max().unwrap_or(20).max(util::width(&m.title)) + 8;
    let h = u16::try_from(m.items.len() + 3).unwrap_or(20);
    let r = centered(area, u16::try_from(w).unwrap_or(40).min(70), h);
    let inner = frame_block(f, r, p, format!(" {} ", util::trunc(&m.title, 60)), false);
    let vis = usize::from(inner.height.saturating_sub(1));
    let start = m.cursor.saturating_sub(vis.saturating_sub(1));
    let mut lines: Vec<Line> = m
        .items
        .iter()
        .enumerate()
        .skip(start)
        .take(vis)
        .map(|(i, (label, _))| {
            if i == m.cursor {
                Line::styled(
                    format!(" ▸ {label} "),
                    Style::new().bg(p.accent).fg(p.chip_fg).add_modifier(Modifier::BOLD),
                )
            } else {
                Line::styled(format!("   {label} "), Style::new().fg(p.fg))
            }
        })
        .collect();
    lines.push(hint_line(p, &[("Enter", "select"), ("Esc", "close")]));
    f.render_widget(Paragraph::new(lines), inner);
}

fn info(f: &mut Frame, area: Rect, app: &App, i: &Info, p: &Palette) {
    let label_w = i.rows.iter().map(|r| util::width(&r.label)).max().unwrap_or(8).min(28);
    let w = 84.min(area.width.saturating_sub(4));
    let value_w = usize::from(w).saturating_sub(label_w + 8);
    let mut lines: Vec<Line> = vec![Line::raw("")];
    for (idx, row) in i.rows.iter().enumerate() {
        let here = idx == i.cursor;
        let k = &row.label;
        let v = if row.sensitive { app.mask(&row.value) } else { row.value.clone() };
        let wrapped = util::wrap(&v, value_w.max(10));
        for (j, part) in wrapped.iter().enumerate() {
            let label = if j == 0 { util::pad(k, label_w) } else { " ".repeat(label_w) };
            let mut st = Style::new().fg(p.fg);
            if here {
                st = st.bg(p.button_bg).add_modifier(Modifier::BOLD);
            }
            lines.push(Line::from(vec![
                Span::styled(if here && j == 0 { "▸ " } else { "  " }, Style::new().fg(p.accent)),
                Span::styled(label, Style::new().fg(p.dim)),
                Span::raw("  "),
                Span::styled(part.clone(), st),
            ]));
        }
    }
    lines.push(Line::raw(""));
    if let Some(n) = &i.note {
        lines.push(Line::styled(n.clone(), Style::new().fg(p.warning)));
    }
    if let Some(data) = i.qr.as_ref().filter(|_| !app.hiding()) {
        let qr = util::qr_lines(data);
        let fits = qr.len() + lines.len() + 5 <= usize::from(area.height)
            && qr.first().is_some_and(|l| l.chars().count() + 4 <= usize::from(w));
        if fits {
            let style = Style::new().fg(Color::Rgb(0, 0, 0)).bg(Color::Rgb(255, 255, 255));
            lines.extend(qr.into_iter().map(|l| Line::from(Span::styled(l, style)).centered()));
        } else {
            lines.push(Line::styled("Enlarge the window to see the QR code", Style::new().fg(p.dim)));
        }
        lines.push(Line::raw(""));
    }
    let mut hints = vec![("y", "copy")];
    if i.open.is_some() {
        hints.push(("o", "open in browser"));
    }
    hints.push(("Esc", "close"));
    lines.push(hint_line(p, &hints));
    let h = u16::try_from(lines.len() + 2).unwrap_or(20);
    let r = centered(area, w, h);
    let inner = frame_block(f, r, p, format!(" {} ", i.title), false);
    f.render_widget(Paragraph::new(lines), inner);
}

fn palette(f: &mut Frame, area: Rect, pl: &PaletteState, p: &Palette) {
    let w = 76.min(area.width.saturating_sub(4));
    let h = 20.min(area.height.saturating_sub(4));
    let r = Rect::new(area.x + area.width.saturating_sub(w) / 2, area.y + 2.min(area.height), w, h);
    let inner = frame_block(f, r, p, " Commands ", false);
    let items = pl.filtered();
    let vis = usize::from(inner.height.saturating_sub(2));
    let start = pl.cursor.saturating_sub(vis.saturating_sub(1));
    let mut lines = vec![
        Line::from(vec![
            Span::styled(" › ", Style::new().fg(p.accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{}▏", pl.query), Style::new().fg(p.fg).add_modifier(Modifier::BOLD)),
            Span::styled(format!("   {}", items.len()), Style::new().fg(p.dim)),
        ]),
        Line::styled("─".repeat(usize::from(inner.width)), Style::new().fg(p.border)),
    ];
    for (i, (label, _)) in items.iter().enumerate().skip(start).take(vis) {
        let text = util::trunc(label, usize::from(inner.width.saturating_sub(4)));
        if i == pl.cursor {
            lines.push(Line::styled(
                format!(" ▸ {text} "),
                Style::new().bg(p.accent).fg(p.chip_fg).add_modifier(Modifier::BOLD),
            ));
        } else {
            lines.push(Line::styled(format!("   {text}"), Style::new().fg(p.fg)));
        }
    }
    f.render_widget(Paragraph::new(lines), inner);
}
