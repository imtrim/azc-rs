use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::{bold, panel, section_color, section_title, tone_color};
use crate::{
    tui::{
        app::App,
        detail::{Focusable, build},
        theme::Palette,
    },
    util,
};

const BUTTONS_W: u16 = 30;
const WIDE_MIN: u16 = 100;

pub fn draw(f: &mut Frame, area: Rect, app: &mut App, p: &Palette) {
    let wide = area.width >= WIDE_MIN;
    app.detail_wide = wide;
    let text_w = if wide { area.width.saturating_sub(BUTTONS_W + 5) } else { area.width.saturating_sub(4) };
    app.detail_width = usize::from(text_w);
    let Some(model) = build(app, app.detail_width) else { return };
    if let Some(d) = app.detail.as_mut() {
        d.title.clone_from(&model.title);
    }
    let focusables = model.focusables();
    let (cursor, mut scroll) = app.detail.as_ref().map_or((0, 0), |d| (d.cursor, d.scroll));
    let cursor = cursor.min(focusables.len().saturating_sub(1));
    let current = focusables.get(cursor).copied();

    let spin = if model.loading { format!(" {}", app.spinner()) } else { String::new() };
    let color = section_color(p, &app.section);
    let mut title = vec![Span::styled(format!(" {} → {}", section_title(&app.section), model.title), bold(color))];
    if !model.badge.is_empty() {
        title.push(Span::styled(format!(" {}", model.badge), Style::new().fg(p.dim)));
    }
    title.push(Span::styled(format!("{spin} "), bold(color)));
    let block = panel(p, Line::from(title), color);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let header = |text: String| Line::styled(text, Style::new().fg(p.header).add_modifier(Modifier::BOLD));
    let button = |i: usize, label: &str, danger: bool, w: usize| {
        let here = current == Some(Focusable::Button(i));
        let style = match (here, danger) {
            (true, _) => Style::new().bg(p.accent).fg(p.chip_fg).add_modifier(Modifier::BOLD),
            (false, true) => Style::new().fg(p.error),
            (false, false) => Style::new().fg(p.fg),
        };
        Line::from(vec![
            Span::styled(if here { "▸ " } else { "  " }, Style::new().fg(p.accent)),
            Span::styled(util::fit(label, w), style),
        ])
    };

    let info_area = if wide {
        let [a, _, b] = Layout::horizontal([Constraint::Min(20), Constraint::Length(1), Constraint::Length(BUTTONS_W)])
            .areas(inner);
        if !model.buttons.is_empty() {
            let w = usize::from(BUTTONS_W.saturating_sub(3));
            let mut lines = vec![header("Actions".into())];
            lines.extend(model.buttons.iter().enumerate().map(|(i, btn)| button(i, &btn.label, btn.danger, w)));
            let h = usize::from(b.height);
            let btn_scroll = match current {
                Some(Focusable::Button(i)) if i + 2 > h => i + 2 - h,
                _ => 0,
            };
            f.render_widget(Paragraph::new(lines).scroll((u16::try_from(btn_scroll).unwrap_or(0), 0)), b);
        }
        a
    } else {
        inner
    };

    let w = usize::from(info_area.width);
    let mut lines: Vec<Line> = Vec::new();
    let mut focus_line = None;
    if model.collapsible && !model.buttons.is_empty() {
        let here = current == Some(Focusable::Toggle);
        if here {
            focus_line = Some(0);
        }
        let arrow = if model.open { "▾" } else { "▸" };
        let mut style = Style::new().fg(p.header).add_modifier(Modifier::BOLD);
        if here {
            style = style.bg(p.button_bg);
        }
        lines.push(Line::styled(format!("{arrow} Actions ({})", model.buttons.len()), style));
        if model.open {
            let bw = w.saturating_sub(2).min(40);
            for (i, btn) in model.buttons.iter().enumerate() {
                if current == Some(Focusable::Button(i)) {
                    focus_line = Some(lines.len());
                }
                lines.push(button(i, &btn.label, btn.danger, bw));
            }
        }
        lines.push(Line::raw(""));
    }
    for (si, s) in model.sections.iter().enumerate() {
        if si > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::styled(s.title.clone(), Style::new().fg(p.header).add_modifier(Modifier::BOLD)));
        lines.push(Line::styled("─".repeat(w.min(40)), Style::new().fg(p.border)));
        let label_w = s.rows.iter().map(|r| util::width(&r.label)).max().unwrap_or(0).min(26);
        for (ri, r) in s.rows.iter().enumerate() {
            let focused = current == Some(Focusable::Row(si, ri));
            if focused {
                focus_line = Some(lines.len());
            }
            let value = r.shown(app);
            let mut vstyle = Style::new().fg(r.tone.map_or(p.fg, |t| tone_color(p, t)));
            if focused {
                vstyle = vstyle.bg(p.button_bg).add_modifier(Modifier::BOLD);
            }
            let room = w.saturating_sub(label_w + 4 + util::width(&r.prefix));
            lines.push(Line::from(vec![
                Span::styled(if focused { "▸ " } else { "  " }, Style::new().fg(p.accent)),
                Span::styled(util::fit(&r.label, label_w), Style::new().fg(p.dim)),
                Span::raw("  "),
                Span::styled(r.prefix.clone(), Style::new().fg(p.dim)),
                Span::styled(util::trunc(&value, room), vstyle),
            ]));
        }
    }
    if !model.text.is_empty() {
        lines.push(Line::raw(""));
        for t in &model.text {
            let mut style = Style::new().fg(t.tone.map_or(p.fg, |x| tone_color(p, x)));
            if t.bold {
                style = style.add_modifier(Modifier::BOLD);
            }
            lines.push(Line::styled(t.text.clone(), style));
        }
    }

    let h = usize::from(info_area.height);
    let max_scroll = lines.len().saturating_sub(h);
    let mut s = usize::from(scroll).min(max_scroll);
    if let Some(fl) = focus_line {
        let last = cursor + 1 >= focusables.len();
        if fl < s && !last {
            s = fl.saturating_sub(2);
        } else if fl >= s + h {
            s = fl + 1 - h;
        }
    }
    scroll = u16::try_from(s).unwrap_or(0);
    if let Some(d) = app.detail.as_mut() {
        d.scroll = scroll;
        d.cursor = cursor;
    }
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), info_area);
}
