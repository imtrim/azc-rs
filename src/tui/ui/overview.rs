use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget, Widget},
};

use super::{
    Group, bold,
    content::{Col, Fit, col, fitted_table_buf},
    panel, tone_color,
};
use crate::{
    api::models::Service,
    tui::{app::App, theme::Palette},
    util::{self, Tone, fmt_date, fmt_left, money, term_short},
};

enum Body {
    Lines(Vec<Line<'static>>),
    Expiring,
}

struct Card {
    title: &'static str,
    color: Color,
    body: Body,
    height: u16,
}

impl Card {
    fn lines(title: &'static str, color: Color, lines: Vec<Line<'static>>) -> Self {
        let height = u16::try_from(lines.len()).unwrap_or(1).max(1) + 2;
        Self { title, color, body: Body::Lines(lines), height }
    }
}

fn stack_height(cards: &[&Card]) -> u16 {
    cards.iter().map(|c| c.height).sum()
}

pub fn draw(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let w = area.width;
    let (per_row, tile_rows) = match w {
        120.. => (6, 1),
        60.. => (3, 2),
        _ => (2, 3),
    };
    let tiles_h = 4 * tile_rows;
    let wide = w >= 110;

    let expiring_rows = app.items().len();
    let mut expiring = Card {
        title: if expiring_rows > 0 { "Expiring soon · P renew all" } else { "Expiring soon" },
        color: p.warning,
        body: Body::Expiring,
        height: u16::try_from(expiring_rows.max(1)).unwrap_or(1).min(10) + 3,
    };
    let services = Card::lines("Services by category", Group::Services.color(p), category_lines(app, p));
    let payments = Card::lines("Recent payments", p.accent, payment_lines(app, p, usize::from(w)));
    let notes = Card::lines("Latest notifications", p.header, notification_lines(app, p, usize::from(w)));
    let account = Card::lines("Account", Group::Account.color(p), account_lines(app, p));
    let notice_lines = notice_lines(app, p, usize::from(w).saturating_sub(4));
    let notices = (!notice_lines.is_empty()).then(|| Card::lines("Aéza notices", p.error, notice_lines));
    let tasks = task_lines(app, p);
    let tasks = (!tasks.is_empty()).then(|| Card::lines("Tasks in progress", p.accent, tasks));

    let body_h = |exp: &Card| -> u16 {
        if wide {
            let mut left = vec![exp, &services];
            left.extend(tasks.as_ref());
            stack_height(&left).max(stack_height(&[&payments, &notes, &account]))
        } else {
            let mut all = vec![exp, &services, &payments, &notes, &account];
            all.extend(tasks.as_ref());
            stack_height(&all)
        }
    };
    let notices_h = notices.as_ref().map_or(0, |c| c.height);
    let natural = tiles_h + 1 + notices_h + body_h(&expiring);
    if natural < area.height {
        expiring.height += area.height - natural;
    }
    let total = natural.max(area.height);

    let canvas = Rect::new(0, 0, w, total);
    let mut buf = Buffer::empty(canvas);
    let [tiles_area, _, notices_area, body] = Layout::vertical([
        Constraint::Length(tiles_h),
        Constraint::Length(1),
        Constraint::Length(notices_h),
        Constraint::Min(0),
    ])
    .areas(canvas);
    tiles(&mut buf, tiles_area, app, p, per_row);
    if let Some(c) = &notices {
        render_card(&mut buf, notices_area, app, p, c);
    }

    let place = |buf: &mut Buffer, area: Rect, cards: Vec<&Card>| {
        let mut y = area.y;
        for c in cards {
            let rect = Rect::new(area.x, y, area.width, c.height.min(area.bottom().saturating_sub(y)));
            render_card(buf, rect, app, p, c);
            y += c.height;
        }
    };
    if wide {
        let [l, _, r] =
            Layout::horizontal([Constraint::Fill(3), Constraint::Length(1), Constraint::Fill(2)]).areas(body);
        let mut left = vec![&expiring, &services];
        left.extend(tasks.as_ref());
        place(&mut buf, l, left);
        place(&mut buf, r, vec![&payments, &notes, &account]);
    } else {
        let mut all = vec![&expiring, &services, &payments, &notes, &account];
        all.extend(tasks.as_ref());
        place(&mut buf, body, all);
    }

    let max_scroll = total.saturating_sub(area.height);
    app.overview_scroll = app.overview_scroll.min(max_scroll);
    let scroll = app.overview_scroll;
    let out = f.buffer_mut();
    for y in 0..area.height {
        for x in 0..w {
            out[(area.x + x, area.y + y)] = buf[(x, y + scroll)].clone();
        }
    }
    if max_scroll > 0 {
        let bar = Rect::new(area.right(), area.y, 1, area.height);
        let mut state = ScrollbarState::new(usize::from(max_scroll)).position(usize::from(scroll));
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_style(Style::new().fg(p.border))
            .thumb_style(Style::new().fg(p.accent))
            .render(bar, out, &mut state);
    }
}

fn render_card(buf: &mut Buffer, area: Rect, app: &App, p: &Palette, card: &Card) {
    if area.height < 2 {
        return;
    }
    let block = panel(p, Line::from(Span::styled(format!(" {} ", card.title), bold(card.color))), p.border);
    let inner = block.inner(area);
    block.render(area, buf);
    match &card.body {
        Body::Lines(lines) => Paragraph::new(lines.clone()).render(inner, buf),
        Body::Expiring => expiring(buf, inner, app, p),
    }
}

fn expiring(buf: &mut Buffer, area: Rect, app: &App, p: &Palette) {
    let slot = &app.data.expiring;
    let cur = app.currency();
    let (show_ip, show_price) = (area.width >= 72, area.width >= 50);
    let rows: Vec<Vec<Col>> = slot
        .list()
        .iter()
        .filter(|x| app.matches(&[&x.service_name, &x.ip]))
        .map(|x| {
            let tone = tone_color(p, util::expiry_tone(&x.expires_at, Tone::Info));
            let mut row = vec![(x.service_name.clone(), bold(p.fg))];
            if show_ip {
                row.push(col(app.mask(&x.ip), p.fg));
            }
            row.extend([col(fmt_date(&x.expires_at), tone), col(fmt_left(&x.expires_at), tone)]);
            if show_price {
                row.push(col(format!("{}/{}", app.mask(&money(x.price, &cur)), term_short(&x.payment_term)), p.fg));
            }
            row
        })
        .collect();
    if rows.is_empty() {
        let line = match (&slot.data, &slot.error) {
            (None, _) if slot.loading => Line::styled(format!("{} loading…", app.spinner()), Style::new().fg(p.dim)),
            (None, Some(e)) => Line::styled(e.clone(), Style::new().fg(p.error)),
            _ => Line::styled("✓ All paid, nothing expiring soon", Style::new().fg(p.success)),
        };
        Paragraph::new(line).render(area, buf);
        return;
    }
    let mut header = vec!["Service"];
    if show_ip {
        header.push("IP");
    }
    header.extend(["Until", "Left"]);
    if show_price {
        header.push("Price");
    }
    fitted_table_buf(buf, area, app, p, &header, Fit { flex: 0, name: 0, drop: &[] }, rows);
}

fn tiles(buf: &mut Buffer, area: Rect, app: &App, p: &Palette, per_row: u16) {
    let cur = app.currency();
    let services: Vec<&Service> = app.data.services.list().iter().filter(|s| app.category(s) != util::DOMAIN).collect();
    let active = services.iter().filter(|s| s.status == "active").count();
    let attention =
        services.iter().filter(|s| matches!(s.status.as_str(), "suspended" | "prolong_wait" | "blocked")).count();
    let monthly = monthly(app.data.services.list().iter());
    let acc = app.data.account.data.as_ref();
    let days = acc.filter(|_| monthly > 0.0).map(|a| (a.balance / (monthly / 30.0)).floor().max(0.0));
    let bought = app.purchased_domains().len();
    let added = app.data.domains.list().len();
    let tickets = app.data.tickets.data.as_ref();
    let notes = app.data.notifications.list();
    let unread = notes.iter().filter(|n| !n.is_read).count();
    let plain = |t: String, c: Color| Span::styled(t, Style::new().fg(c));

    let tiles: Vec<(&str, Color, Span, Vec<Span>)> = vec![
        (
            "Balance",
            p.success,
            Span::styled(
                acc.map_or_else(|| "—".into(), |a| app.mask(&money(a.balance, &cur))),
                bold(if acc.is_some_and(|a| a.balance < 0.0) { p.error } else { p.fg }),
            ),
            acc.map(|a| vec![plain("bonus ".into(), p.fg), plain(app.mask(&money(a.bonus_balance, &cur)), p.success)])
                .unwrap_or_default(),
        ),
        (
            "Per month",
            p.accent,
            Span::styled(app.mask(&money(monthly, &cur)), bold(p.fg)),
            days.map(|d| {
                vec![
                    plain("lasts ".into(), p.fg),
                    plain(format!("~{} days", util::num(d)), if d < 7.0 { p.warning } else { p.success }),
                ]
            })
            .unwrap_or_default(),
        ),
        ("Services", Group::Services.color(p), Span::styled(services.len().to_string(), bold(p.count)), {
            let mut v = vec![plain(format!("{active} active"), p.success)];
            if attention > 0 {
                v.push(plain(format!(" · {attention} attention"), p.warning));
            }
            v
        }),
        (
            "Domains",
            Group::Domains.color(p),
            Span::styled((bought + added).to_string(), bold(p.count)),
            vec![plain(format!("{bought} purchased · {added} added"), p.fg)],
        ),
        (
            "Tickets",
            Group::Account.color(p),
            Span::styled(tickets.map_or_else(|| "—".into(), |t| t.open.len().to_string()), bold(p.count)),
            match tickets.map(|t| t.total_unread) {
                Some(n) if n > 0 => vec![plain(format!("● {n} unread"), p.warning)],
                Some(_) => vec![plain("open, all read".into(), p.fg)],
                None => Vec::new(),
            },
        ),
        (
            "Notifications",
            p.warning,
            Span::styled(unread.to_string(), bold(if unread > 0 { p.warning } else { p.count })),
            vec![plain(format!("unread of {}", notes.len()), p.fg)],
        ),
    ];
    let rows: Vec<Rect> = Layout::vertical(vec![Constraint::Length(4); usize::from(area.height / 4)])
        .split(area)
        .iter()
        .flat_map(|r| {
            Layout::horizontal(vec![Constraint::Ratio(1, u32::from(per_row)); usize::from(per_row)]).split(*r).to_vec()
        })
        .collect();
    for ((title, color, big, small), rect) in tiles.into_iter().zip(rows) {
        let block = panel(p, Line::from(Span::styled(format!(" {title} "), bold(color))), p.border);
        let inner = block.inner(rect);
        block.render(rect, buf);
        Paragraph::new(vec![Line::from(big), Line::from(small)]).render(inner, buf);
    }
}

fn monthly<'a>(list: impl Iterator<Item = &'a Service>) -> f64 {
    list.filter(|s| s.status != "deleted").map(|s| util::per_month(s.price, &s.payment_term)).sum()
}

fn category_lines(app: &App, p: &Palette) -> Vec<Line<'static>> {
    let cur = app.currency();
    let mut keys: Vec<&str> = util::SERVICE_CATEGORIES.iter().map(|(k, _)| *k).collect();
    keys.push(util::OTHER);
    let mut lines = Vec::new();
    for k in keys {
        let list: Vec<&Service> = app.data.services.list().iter().filter(|s| app.category(s) == k).collect();
        if list.is_empty() {
            continue;
        }
        let active = list.iter().filter(|s| s.status == "active").count();
        let other = list.len() - active;
        let price = format!("{}/mo", app.mask(&money(monthly(list.iter().copied()), &cur)));
        let mut spans = vec![
            Span::styled(util::fit(util::category_label(k), 20), Style::new().fg(p.fg)),
            Span::styled(util::fit(&list.len().to_string(), 4), bold(p.count)),
            Span::styled(util::fit(&price, 16), Style::new().fg(p.accent)),
            Span::styled(format!("{active} active"), Style::new().fg(p.success)),
        ];
        if other > 0 {
            spans.push(Span::styled(format!(" · {other} other"), Style::new().fg(p.warning)));
        }
        lines.push(Line::from(spans));
    }
    if lines.is_empty() {
        lines.push(Line::styled("no services yet", Style::new().fg(p.fg)));
    }
    lines
}

fn payment_lines(app: &App, p: &Palette, width: usize) -> Vec<Line<'static>> {
    let cur = app.currency();
    let w = width.min(60).saturating_sub(4);
    let tx = app.data.transactions.list();
    if tx.is_empty() {
        return vec![Line::styled("no payments yet", Style::new().fg(p.fg))];
    }
    tx.iter()
        .take(6)
        .map(|t| {
            let at = if t.performed_at.is_empty() { &t.created_at } else { &t.performed_at };
            let amount = app.mask(&money(t.amount, &cur));
            let kind = util::transaction_type(&t.kind);
            let room = w.saturating_sub(util::width(&amount) + 12);
            Line::from(vec![
                Span::styled(format!("{}  ", fmt_date(at)), Style::new().fg(p.dim)),
                Span::styled(util::fit(kind, room), Style::new().fg(p.fg)),
                Span::styled(amount, bold(if t.amount < 0.0 { p.error } else { p.success })),
            ])
        })
        .collect()
}

fn notification_lines(app: &App, p: &Palette, width: usize) -> Vec<Line<'static>> {
    let notes = app.data.notifications.list();
    if notes.is_empty() {
        return vec![Line::styled("nothing new", Style::new().fg(p.fg))];
    }
    let w = width.saturating_sub(8);
    notes
        .iter()
        .take(5)
        .map(|n| {
            let text = util::strip_html(&n.text).replace('\n', " ");
            let (dot, color) = if n.is_read { ("○ ", p.dim) } else { ("● ", p.warning) };
            Line::from(vec![
                Span::styled(dot, Style::new().fg(color)),
                Span::styled(util::trunc(&text, w), Style::new().fg(if n.is_read { p.fg } else { p.warning })),
            ])
        })
        .collect()
}

fn account_lines(app: &App, p: &Palette) -> Vec<Line<'static>> {
    let Some(a) = app.data.account.data.as_ref() else {
        return vec![Line::styled(format!("{} loading…", app.spinner()), Style::new().fg(p.dim))];
    };
    let row = |k: &str, v: String, color: Color| {
        Line::from(vec![
            Span::styled(util::fit(k, 9), Style::new().fg(p.accent)),
            Span::styled(v, Style::new().fg(color)),
        ])
    };
    let mut lines = vec![row("ID", a.id.to_string(), p.fg)];
    if !a.profile_name().is_empty() {
        lines.push(row("Name", app.mask(a.profile_name()), p.fg));
    }
    lines.push(row("Email", app.mask(&a.email), p.fg));
    if let Some(pin) = a.support_pin() {
        lines.push(row("PIN", app.mask(&pin), p.fg));
    }
    lines.extend([
        row("Profile", app.mask(&app.profile), p.fg),
        match (a.tfa_enabled, a.tfa.as_deref().filter(|m| !m.is_empty())) {
            (true, Some(method)) => row("2FA", format!("on · {method}"), p.success),
            (true, None) => row("2FA", "on".into(), p.success),
            (false, _) => row("2FA", format!("off · enable on {}", app.site().panel()), p.warning),
        },
    ]);
    lines
}

fn notice_lines(app: &App, p: &Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for a in app.data.alerts.list() {
        if !lines.is_empty() {
            lines.push(Line::raw(""));
        }
        if !a.title.trim().is_empty() {
            lines.push(Line::styled(util::strip_html(&a.title), bold(p.warning)));
        }
        for l in util::wrap(&util::strip_html(&a.body), width) {
            lines.push(Line::styled(l, Style::new().fg(p.fg)));
        }
    }
    lines
}

fn task_lines(app: &App, p: &Palette) -> Vec<Line<'static>> {
    app.data
        .services
        .list()
        .iter()
        .filter(|s| s.task_running())
        .take(6)
        .map(|s| {
            let task = s.active_task().map_or_else(|| "activation".to_string(), |t| t.title().to_string());
            Line::from(vec![
                Span::styled(format!("{} ", app.spinner()), Style::new().fg(p.accent)),
                Span::styled(s.title(), bold(p.fg)),
                Span::styled(format!("  {task}"), Style::new().fg(p.accent)),
            ])
        })
        .collect()
}
