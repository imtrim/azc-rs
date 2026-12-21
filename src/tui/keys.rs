use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{
    actions::{self, Action, Op},
    app::{App, DetailKind, DomainKind, Focus, Info, InfoRow, Item, Level, Menu, Overlay, Section},
    detail,
    forms::FormEvent,
    pay::PayAction,
    settings,
};
use crate::{
    config::KeyMode,
    util::{fmt_dt, money, strip_html, transaction_type},
};

pub const REVEAL_KEY: char = 'v';
const REVEAL_HOLD: Duration = Duration::from_millis(700);
const REVEAL_MAX: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Top,
    Bottom,
}

pub fn nav(mode: KeyMode, code: KeyCode) -> Option<Nav> {
    let arrows = match code {
        KeyCode::Up => Some(Nav::Up),
        KeyCode::Down => Some(Nav::Down),
        KeyCode::Left => Some(Nav::Left),
        KeyCode::Right => Some(Nav::Right),
        KeyCode::Home => Some(Nav::Top),
        KeyCode::End => Some(Nav::Bottom),
        _ => None,
    };
    let vim = match code {
        KeyCode::Char('k') => Some(Nav::Up),
        KeyCode::Char('j') => Some(Nav::Down),
        KeyCode::Char('h') => Some(Nav::Left),
        KeyCode::Char('l') => Some(Nav::Right),
        KeyCode::Char('g') => Some(Nav::Top),
        KeyCode::Char('G') => Some(Nav::Bottom),
        _ => None,
    };
    arrows.filter(|_| mode.arrows()).or(vim.filter(|_| mode.vim()))
}

pub fn on_paste(app: &mut App, text: &str) {
    match &mut app.overlay {
        Some(Overlay::Form(f)) => f.paste(text),
        Some(Overlay::Confirm(c)) if c.typed.is_some() => c.input.push_str(text.trim()),
        Some(Overlay::Palette(p)) => p.query.push_str(text.trim()),
        None if app.filter_input => app.filter.push_str(text.trim()),
        _ => {}
    }
}

fn reveal_key(app: &mut App, k: KeyEvent) -> bool {
    if k.code != KeyCode::Char(REVEAL_KEY) || app.overlay.is_some() || app.filter_input {
        return false;
    }
    app.reveal_until = match k.kind {
        KeyEventKind::Release => None,
        _ if app.key_release => Some(Instant::now() + REVEAL_MAX),
        _ => Some(Instant::now() + REVEAL_HOLD),
    };
    true
}

pub fn on_key(app: &mut App, k: KeyEvent) {
    if reveal_key(app, k) || k.kind == KeyEventKind::Release {
        return;
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && k.code == KeyCode::Char('c') {
        app.quit = true;
        return;
    }
    if app.overlay.is_some() {
        overlay_key(app, k);
        return;
    }
    if app.filter_input {
        filter_key(app, k);
        return;
    }
    if ctrl && matches!(k.code, KeyCode::Char('k' | 'p')) {
        actions::open_palette(app);
        return;
    }
    match k.code {
        KeyCode::Char('q') => actions::request_quit(app),
        KeyCode::Char('?') => app.overlay = Some(Overlay::Help),
        KeyCode::Char('r') => app.refresh_all(),
        KeyCode::Char('L') => app.overlay = Some(Overlay::Log),
        KeyCode::Char('t') => {
            let t = app.cfg.theme.next();
            app.set_theme(t);
        }
        KeyCode::Char('/') if app.focus != Focus::Detail => {
            app.filter_input = true;
            app.focus = Focus::Content;
        }
        _ => match app.focus {
            Focus::Sidebar => sidebar_key(app, k),
            Focus::Content => content_key(app, k),
            Focus::Detail => detail_key(app, k),
        },
    }
}

fn filter_key(app: &mut App, k: KeyEvent) {
    match k.code {
        KeyCode::Esc => {
            app.filter.clear();
            app.filter_input = false;
        }
        KeyCode::Enter | KeyCode::Down | KeyCode::Tab => app.filter_input = false,
        KeyCode::Backspace => {
            app.filter.pop();
        }
        KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => app.filter.clear(),
        KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => app.filter.push(c),
        _ => {}
    }
    app.set_selected(0);
}

fn sidebar_key(app: &mut App, k: KeyEvent) {
    let nav_list = app.nav_sections();
    let n = nav_list.len();
    let pos = nav_list.iter().position(|s| *s == app.section).unwrap_or(0);
    let go = |i: usize| nav_list[i].clone();
    match (nav(app.cfg.keys, k.code), k.code) {
        (Some(Nav::Up), _) => app.set_section(go((pos + n - 1) % n)),
        (Some(Nav::Down), _) => app.set_section(go((pos + 1) % n)),
        (Some(Nav::Top), _) => app.set_section(go(0)),
        (Some(Nav::Bottom), _) => app.set_section(go(n - 1)),
        (Some(Nav::Right), _) | (_, KeyCode::Enter | KeyCode::Tab) => {
            if matches!(app.section, Section::Settings | Section::Overview | Section::Referral | Section::Finance)
                || !app.items().is_empty()
            {
                app.focus = Focus::Content;
            }
        }
        (_, KeyCode::Char('n')) => new_in_section(app),
        _ => {}
    }
}

fn new_in_section(app: &mut App) {
    match app.section {
        Section::SshKeys => actions::trigger(app, Action::AddSshKey),
        Section::ApiKeys => actions::trigger(app, Action::NewApiKey),
        Section::Bonuses => actions::trigger(app, Action::PromoCode),
        Section::Services(_) => actions::trigger(app, Action::Pay(PayAction::Order)),
        Section::Finance => actions::trigger(app, Action::Pay(PayAction::TopUp(None))),
        Section::Domains(DomainKind::All | DomainKind::Added) => actions::trigger(app, Action::AddDomain),
        Section::Tickets => actions::trigger(app, Action::NewTicket(None)),
        _ => {}
    }
}

fn content_key(app: &mut App, k: KeyEvent) {
    let items = app.items();
    let n = items.len();
    let sel = app.selected_in(n);
    let item = items.get(sel).copied();
    match (nav(app.cfg.keys, k.code), k.code) {
        (Some(Nav::Up), _) if sel == 0 && app.section == Section::Overview => {
            app.overview_scroll = app.overview_scroll.saturating_sub(1);
        }
        (Some(Nav::Up), _) => app.set_selected(sel.saturating_sub(1)),
        (Some(Nav::Down), _) => {
            if sel + 1 < n {
                app.set_selected(sel + 1);
            } else if app.section == Section::Overview {
                app.overview_scroll = app.overview_scroll.saturating_add(1);
            }
        }
        (_, KeyCode::PageDown) if app.section == Section::Overview => {
            app.overview_scroll = app.overview_scroll.saturating_add(5);
        }
        (_, KeyCode::PageUp) if app.section == Section::Overview => {
            app.overview_scroll = app.overview_scroll.saturating_sub(5);
        }
        (Some(Nav::Left), _) => app.focus = Focus::Sidebar,
        (Some(Nav::Top), _) => app.set_selected(0),
        (Some(Nav::Bottom), _) => app.set_selected(n.saturating_sub(1)),
        (_, KeyCode::Esc | KeyCode::Backspace) => {
            if app.filter.is_empty() {
                app.focus = Focus::Sidebar;
            } else {
                app.filter.clear();
            }
        }
        (_, KeyCode::Tab) => app.focus = Focus::Sidebar,
        (_, KeyCode::PageDown) => app.set_selected((sel + 10).min(n.saturating_sub(1))),
        (_, KeyCode::PageUp) => app.set_selected(sel.saturating_sub(10)),
        (Some(Nav::Right), _) | (_, KeyCode::Enter) => {
            if let Some(item) = item {
                activate_item(app, item);
            }
        }
        (_, KeyCode::Char('a')) => match (item, &app.section) {
            (Some(Item::Service(id)), _) => actions::trigger(app, Action::ServiceMenu(id)),
            (_, Section::Finance) => actions::trigger(app, Action::Pay(PayAction::FinanceMenu)),
            (_, Section::Referral) => actions::trigger(app, Action::Pay(PayAction::ReferralMenu)),
            _ => {}
        },
        (_, KeyCode::Char('n')) => new_in_section(app),
        (_, KeyCode::Char('d') | KeyCode::Delete) => match item {
            Some(Item::SshKey(id)) => actions::trigger(app, Action::DeleteSshKey(id)),
            Some(Item::ApiKey(id)) => actions::trigger(app, Action::DeleteApiKey(id)),
            Some(Item::Session(id)) => actions::trigger(app, Action::CloseSession(id)),
            Some(Item::Domain(id)) => actions::trigger(app, Action::DeleteDomain(id)),
            _ => {}
        },
        (_, KeyCode::Char('y')) if app.section == Section::Referral => actions::trigger(app, Action::CopyReferral),
        (_, KeyCode::Char('y')) => {
            if let Some(text) = item.and_then(|i| primary_value(app, i)) {
                actions::copy(app, &text, false);
            }
        }
        (_, KeyCode::Char('R')) if app.section == Section::Notifications => {
            actions::trigger(app, Action::NotificationsReadAll);
        }
        (_, KeyCode::Char('P')) if app.section == Section::Overview => actions::trigger(app, Action::RenewExpiring),
        _ => {}
    }
}

fn primary_value(app: &App, item: Item) -> Option<String> {
    let d = &app.data;
    match item {
        Item::Service(id) => app.find_service(id).map(|s| s.ip.clone()).filter(|s| !s.is_empty()),
        Item::Domain(id) => d.domains.list().iter().find(|x| x.id == id).map(|x| x.name.clone()),
        Item::SshKey(id) => d.ssh_keys.list().iter().find(|x| x.id == id).map(|x| x.public_key.clone()),
        Item::Session(id) => d.sessions.list().iter().find(|x| x.id == id).map(|x| x.ip.clone()),
        Item::Setting(s) if s.is_info() => Some(s.value(app)),
        _ => None,
    }
}

fn activate_item(app: &mut App, item: Item) {
    let d = &app.data;
    let info = match item {
        Item::Service(id) => return app.open_detail(DetailKind::Service(id)),
        Item::Domain(id) => return app.open_detail(DetailKind::Domain(id)),
        Item::SshKey(id) => return app.open_detail(DetailKind::SshKey(id)),
        Item::Ticket(id) => return app.open_detail(DetailKind::Ticket(id)),
        Item::Setting(s) => return settings::activate(app, s),
        Item::Notification(id) => {
            let Some(n) = d.notifications.list().iter().find(|n| n.id == id) else { return };
            let unread = !n.is_read;
            let info = Info::new(fmt_dt(&n.created_at), vec![InfoRow::new("Text", strip_html(&n.text))]);
            if unread {
                actions::run_op(app, Op::NotificationRead(id));
            }
            info
        }
        Item::Transaction(id) => {
            let Some(t) = d.transactions.list().iter().find(|t| t.id == id) else { return };
            let cur = app.currency();
            let mut rows = vec![
                InfoRow::new("ID", t.id.to_string()),
                InfoRow::new("Type", transaction_type(&t.kind)),
                InfoRow::sensitive("Amount", money(t.amount, &cur)),
                InfoRow::new("Status", crate::util::transaction_status(&t.status).0),
                InfoRow::new("Created", fmt_dt(&t.created_at)),
                InfoRow::new("Performed", fmt_dt(&t.performed_at)),
            ];
            if t.bonus_amount != 0.0 {
                rows.push(InfoRow::sensitive("Bonus", money(t.bonus_amount, &cur)));
            }
            if let Some(s) = t.service_id {
                rows.push(InfoRow::new("Service", s.to_string()));
            }
            Info::new("Transaction", rows)
        }
        Item::ApiKey(id) => return app.open_detail(DetailKind::ApiKey(id)),
        Item::Session(id) => return app.open_detail(DetailKind::Session(id)),
        Item::Bonus(id) => return actions::trigger(app, Action::ActivateBonus(id)),
        Item::Referral(_) => return actions::trigger(app, Action::CopyReferral),
    };
    app.overlay = Some(Overlay::Info(info));
}

fn detail_key(app: &mut App, k: KeyEvent) {
    let Some(model) = detail::build(app, app.detail_width) else {
        app.close_detail();
        return;
    };
    let nf = model.focusables().len();
    let has_text = !model.text.is_empty();
    let mode = app.cfg.keys;
    let Some(d) = app.detail.as_mut() else { return };
    match (nav(mode, k.code), k.code) {
        (Some(Nav::Left), _) | (_, KeyCode::Esc | KeyCode::Backspace) => app.close_detail(),
        (Some(Nav::Up), _) => {
            if has_text && d.scroll > 0 && d.cursor + 1 >= nf {
                d.scroll -= 1;
            } else {
                d.cursor = d.cursor.saturating_sub(1);
            }
        }
        (Some(Nav::Down), _) => {
            if d.cursor + 1 < nf {
                d.cursor += 1;
            } else if has_text {
                d.scroll = d.scroll.saturating_add(1);
            }
        }
        (Some(Nav::Top), _) => {
            d.cursor = 0;
            d.scroll = 0;
        }
        (Some(Nav::Bottom), _) => {
            d.cursor = nf.saturating_sub(1);
            if has_text {
                d.scroll = u16::MAX;
            }
        }
        (_, KeyCode::PageDown) => d.scroll = d.scroll.saturating_add(10),
        (_, KeyCode::PageUp) => d.scroll = d.scroll.saturating_sub(10),
        (_, KeyCode::Enter | KeyCode::Char(' ')) => {
            if let Some(a) = model.activate(d.cursor) {
                actions::trigger(app, a);
            }
        }
        (_, KeyCode::Char('y')) => {
            if let Some((v, secret)) = model.copy_value(d.cursor) {
                actions::copy(app, &v, secret);
            }
        }
        (_, KeyCode::Char('s')) => app.show_secrets = !app.show_secrets,
        (_, KeyCode::Char('a')) => {
            let items: Vec<(String, Action)> =
                model.buttons.iter().map(|b| (b.label.clone(), b.action.clone())).collect();
            if !items.is_empty() {
                app.overlay = Some(Overlay::Menu(Menu { title: model.title, items, cursor: 0 }));
            }
        }
        (_, KeyCode::Char('n')) => {
            if let DetailKind::Domain(id) = d.kind {
                actions::trigger(app, Action::AddRecord(id));
            }
        }
        _ => {}
    }
}

fn list_nav(mode: KeyMode, code: KeyCode, cursor: &mut usize, len: usize) -> bool {
    match nav(mode, code) {
        Some(Nav::Up) => *cursor = cursor.saturating_sub(1),
        Some(Nav::Down) => *cursor = (*cursor + 1).min(len.saturating_sub(1)),
        Some(Nav::Top) => *cursor = 0,
        Some(Nav::Bottom) => *cursor = len.saturating_sub(1),
        _ => return false,
    }
    true
}

fn overlay_key(app: &mut App, k: KeyEvent) {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let mode = app.cfg.keys;
    match app.overlay.as_mut() {
        None => {}
        Some(Overlay::Help | Overlay::Log) => {
            if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?' | 'L')) {
                app.overlay = None;
            }
        }
        Some(Overlay::Loading(..)) => {
            if k.code == KeyCode::Esc {
                app.overlay = None;
            }
        }
        Some(Overlay::Form(f)) => match f.key(k) {
            FormEvent::None => {}
            FormEvent::Cancel => app.overlay = None,
            FormEvent::Submit => actions::submit_form(app),
        },
        Some(Overlay::Confirm(c)) if c.typed.is_some() => match k.code {
            KeyCode::Esc => app.overlay = None,
            KeyCode::Enter => actions::accept_confirm(app),
            KeyCode::Backspace => {
                c.input.pop();
            }
            KeyCode::Char('u') if ctrl => c.input.clear(),
            KeyCode::Char(ch) if !ctrl => c.input.push(ch),
            _ => {}
        },
        Some(Overlay::Confirm(c)) => match k.code {
            KeyCode::Char('q') if c.op.is_none() => actions::accept_confirm(app),
            KeyCode::Enter if matches!(&c.op, Some(Op::Pay(p)) if p.moves_money()) => {}
            KeyCode::Char('y' | 'Y') | KeyCode::Enter => actions::accept_confirm(app),
            KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => app.overlay = None,
            _ => {}
        },
        Some(Overlay::Menu(m)) => {
            if list_nav(mode, k.code, &mut m.cursor, m.items.len()) {
                return;
            }
            match k.code {
                KeyCode::Esc | KeyCode::Char('q') => app.overlay = None,
                KeyCode::Enter => {
                    let action = m.items.get(m.cursor).map(|(_, a)| a.clone());
                    app.overlay = None;
                    if let Some(a) = action {
                        actions::trigger(app, a);
                    }
                }
                _ => {}
            }
        }
        Some(Overlay::Info(info)) => {
            if list_nav(mode, k.code, &mut info.cursor, info.rows.len()) {
                return;
            }
            match k.code {
                KeyCode::Esc | KeyCode::Char('q') => app.overlay = None,
                KeyCode::Char('y') | KeyCode::Enter => {
                    if let Some(r) = info.rows.get(info.cursor).cloned() {
                        actions::copy(app, &r.value, r.secret);
                    }
                }
                KeyCode::Char('o') => {
                    if let Some(url) = info.open.clone() {
                        match crate::clipboard::open_url(&url) {
                            Ok(()) => app.log(Level::Ok, "opened in the browser"),
                            Err(e) => app.log(Level::Warn, e),
                        }
                    }
                }
                _ => {}
            }
        }
        Some(Overlay::Palette(p)) => match k.code {
            KeyCode::Esc => app.overlay = None,
            KeyCode::Up => p.cursor = p.cursor.saturating_sub(1),
            KeyCode::Down => p.cursor = (p.cursor + 1).min(p.filtered().len().saturating_sub(1)),
            KeyCode::Backspace => {
                p.query.pop();
                p.cursor = 0;
            }
            KeyCode::Char('u') if ctrl => {
                p.query.clear();
                p.cursor = 0;
            }
            KeyCode::Char('k') if ctrl => app.overlay = None,
            KeyCode::Char('p') if ctrl => p.cursor = p.cursor.saturating_sub(1),
            KeyCode::Char('j' | 'n') if ctrl => p.cursor = (p.cursor + 1).min(p.filtered().len().saturating_sub(1)),
            KeyCode::Enter => {
                let action = p.filtered().get(p.cursor).map(|(_, a)| a.clone());
                app.overlay = None;
                if let Some(a) = action {
                    actions::trigger(app, a);
                }
            }
            KeyCode::Char(ch) if !ctrl => {
                p.query.push(ch);
                p.cursor = 0;
            }
            _ => {}
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_modes() {
        assert_eq!(nav(KeyMode::Both, KeyCode::Char('j')), Some(Nav::Down));
        assert_eq!(nav(KeyMode::Both, KeyCode::Up), Some(Nav::Up));
        assert_eq!(nav(KeyMode::Arrows, KeyCode::Char('j')), None);
        assert_eq!(nav(KeyMode::Arrows, KeyCode::End), Some(Nav::Bottom));
        assert_eq!(nav(KeyMode::Vim, KeyCode::Left), None);
        assert_eq!(nav(KeyMode::Vim, KeyCode::Char('h')), Some(Nav::Left));
        assert_eq!(nav(KeyMode::Vim, KeyCode::Char('G')), Some(Nav::Bottom));
        assert_eq!(nav(KeyMode::Vim, KeyCode::Char('l')), Some(Nav::Right));
        assert_eq!(nav(KeyMode::Both, KeyCode::Char('g')), Some(Nav::Top));
        assert_eq!(nav(KeyMode::Both, KeyCode::Char('x')), None);
    }

    #[test]
    fn list_navigation_clamps() {
        let mut c = 0;
        assert!(list_nav(KeyMode::Both, KeyCode::Down, &mut c, 3));
        assert!(list_nav(KeyMode::Both, KeyCode::Char('G'), &mut c, 3));
        assert_eq!(c, 2);
        list_nav(KeyMode::Both, KeyCode::Down, &mut c, 3);
        assert_eq!(c, 2);
        list_nav(KeyMode::Both, KeyCode::Char('g'), &mut c, 3);
        assert_eq!(c, 0);
        list_nav(KeyMode::Both, KeyCode::Up, &mut c, 3);
        assert_eq!(c, 0);
        assert!(!list_nav(KeyMode::Arrows, KeyCode::Char('j'), &mut c, 3));
    }
}
