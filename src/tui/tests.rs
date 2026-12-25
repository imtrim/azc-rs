use std::time::Duration;

use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{
    actions::{self, Action, Ctl},
    app::{App, DetailKind, DomainKind, Focus, Item, Level, Msg, Overlay, Section, Source, UpdateMsg, UpdateState},
    pay::PayAction,
    settings::Setting,
    ui,
};
use crate::{
    config::{Config, KeyMode, Site, temp_path},
    testutil::{Mock, Req, ok},
    update::Release,
};

fn list(items: Value) -> (u16, String) {
    let total = items.as_array().map_or(0, Vec::len);
    ok(&json!({"items": items, "total": total}))
}

fn service_json(id: i64, name: &str, slug: &str, ip: &str) -> Value {
    json!({
        "id": id, "name": name, "ip": ip, "status": "active", "typeSlug": slug, "price": 45000,
        "paymentTerm": "month", "expiresAt": "2099-01-01T00:00:00Z", "autoProlong": true, "locationCode": "de",
        "product": {"name": "VIEs-2", "typeName": slug.to_uppercase(), "parameters": {"cpu": 2, "ram": 4, "rom": 60, "net": 1000}},
        "ipv6": [{"value": "2a0e::1", "prefix": 64}]
    })
}

fn routes(r: &Req, _hit: usize) -> (u16, String) {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/errors") => ok(&json!({})),
        ("GET", "/accounts/me") => ok(&json!({
            "email": "owner@example.invalid", "balance": 626150, "bonusBalance": 1000, "currency": "RUB",
            "status": "active", "tfaEnabled": false, "profile": {"name": "Owner Name"},
            "id": 77, "payload": {"supportPIN": "4821"}
        })),
        ("GET", "/services") => list(json!([
            service_json(1, "web-1", "vps", "10.20.30.40"),
            service_json(2, "store", "storage", "10.20.30.41"),
            service_json(6, "shop.invalid", "domain", "")
        ])),
        ("GET", "/services/1") => ok(&json!({
            "id": 1, "name": "web-1", "ip": "10.20.30.40", "status": "active", "typeSlug": "vps",
            "locationCode": "at", "price": 45000, "paymentTerm": "month",
            "product": {"name": "VIEs-2", "typeName": "VPS", "parameters": {"cpu": 2, "rom": 60}},
            "ipv6": [{"value": "2a0e::1", "prefix": 64}],
            "parameters": {"os": "ubuntu_2404", "ram": 4, "net": 1000, "username": "root",
                "ipv4": "10.20.30.40", "hostname": "web-1.example.invalid", "panel": "none"},
            "secureParameters": {"password": "TopSecret99"},
            "backups": true, "schedule": {"type": "weekly", "limit": 3, "weekDay": 2}
        })),
        ("GET", "/services/1/backups/price") => ok(&json!({"price": 9900})),
        ("GET", "/services/types") => list(json!([
            {"slug": "vps", "name": "Виртуальные серверы"}, {"slug": "dedicated", "name": "Выделенные"},
            {"slug": "storage", "name": "Storage", "localedPayload": {"en": {"name": "Storage VPS"}}},
            {"slug": "domain", "name": "Домены"}
        ])),
        ("GET", "/services/expiring") => list(
            json!([{"id": 1, "serviceName": "web-1", "ip": "10.20.30.40", "price": 45000, "paymentTerm": "month", "expiresAt": "2099-01-01T00:00:00Z"}]),
        ),
        ("GET", "/services/1/backups") => {
            list(json!([{"id": 5, "name": "nightly", "status": "active", "size": 1073741824}]))
        }
        ("GET", "/services/1/networks/ipv4") => list(json!([
            {"key": "a1", "value": "10.20.30.40", "gateway": "10.20.30.1", "mask": "24"},
            {"key": "a2", "value": "10.20.30.42", "gateway": "10.20.30.1", "mask": "24", "domain": "mx.example.invalid"}
        ])),
        ("GET", "/services/1/networks/ipv6") => list(json!([
            {"key": "b1", "value": "2a0e::1", "prefix": 64, "gateway": "2a0e::ff", "ips": ["2a0e::1", "2a0e::2"]}
        ])),
        ("GET", p) if p.starts_with("/services/1/stats/") => ok(&json!({"data": [1, 5, 3]})),
        ("GET", "/services/operating-systems") => list(json!([{"slug": "ubuntu-24.04", "name": "Ubuntu 24.04"}])),
        ("GET", "/services/operating-systems/recipes") => list(json!([])),
        ("GET", "/services/1/prices") => ok(&json!({"prices": {"month": 45000}})),
        ("GET", "/services/ssh-keys") => {
            list(json!([{"id": 3, "name": "laptop", "publicKey": "ssh-ed25519 AAAAC3Nza laptop", "autoAssign": true}]))
        }
        ("GET", "/domains") => list(json!([{"id": 4, "name": "example.invalid", "status": "active"}])),
        ("GET", "/domains/4/records") => {
            list(json!([{"id": 8, "type": "A", "name": "@", "content": "10.20.30.40", "ttl": 3600, "isEnabled": true}]))
        }
        ("GET", "/billing/transactions") => {
            list(json!([{"id": 9, "amount": -45000, "type": "prolong", "status": "performed"}]))
        }
        ("GET", "/support/tickets") => ok(
            &json!({"open": [{"id": 11, "name": "Help", "unreadCount": 1}], "solved": [], "closed": [], "totalUnread": 1}),
        ),
        ("GET", "/support/tickets/11/messages") => list(json!([{
            "id": 41, "body": "<p>Hello</p>", "role": "support", "reaction": "none",
            "files": [{"name": "log.txt", "url": "https://files.example.invalid/log.txt"}]
        }])),
        ("GET", "/support/average-response-time") => ok(&json!(754)),
        ("POST", "/files") => {
            let host = r.header("host").unwrap_or_default();
            ok(&json!({"url": format!("http://{host}/storage/k1"), "key": "k1", "contentDisposition": "attachment"}))
        }
        ("PUT", "/storage/k1") => (200, String::new()),
        ("POST", "/files/save") => ok(&json!({"id": 77, "name": "note.txt"})),
        ("GET", "/notifications") => list(json!([{"id": 12, "text": "Invoice", "isRead": false}])),
        ("GET", "/api-keys") => list(json!([{"id": 13, "name": "ci", "isActive": true, "lastIp": "10.9.9.9"}])),
        ("GET", "/sessions") => list(json!([
            {"id": 14, "ip": "10.8.8.8", "agent": "Firefox", "isCurrent": true},
            {"id": 15, "ip": "10.8.8.9", "agent": "Chrome", "isCurrent": false}
        ])),
        ("POST", "/domains") => ok(&json!({
            "id": 7, "name": "new.invalid", "status": "pending_verification", "verificationToken": "vt-1"
        })),
        ("GET", "/domains/nameservers") => ok(&json!({"items": ["ns1.aeza.invalid", "ns2.aeza.invalid"]})),
        ("POST", "/domains/4/verify") => {
            ok(&json!({"id": 4, "name": "example.invalid", "status": "pending_verification"}))
        }
        ("POST", "/domains/check-delegation") => ok(&json!({"delegated": false})),
        ("GET", "/support/categories") => ok(&json!({"items": [
            {"id": 21, "name": "Billing", "isAvailable": true}, {"id": 22, "name": "Hidden", "isAvailable": false}
        ]})),
        ("GET", "/services/1/price") => ok(&json!({
            "totalPrice": 49500, "prolongPrice": 52000, "discount": 500,
            "items": [{"slug": "base", "price": 45000, "count": 1}, {"slug": "ipv4", "price": 5000, "count": 2}]
        })),
        ("GET", "/services/limits") => list(json!([
            {"name": "VPS monthly", "available": 10, "used": 3, "paymentTerms": ["month"]},
            {"name": "Hourly", "available": -1, "used": 1}
        ])),
        ("GET", "/bonuses") => list(json!([
            {"id": 31, "typeSlug": "discount", "payload": {"order": 0.1, "prolong": 0.05}, "duration": 604800,
                "isActivated": false, "isExpired": false},
            {"id": 32, "typeSlug": "bonus_balance", "payload": {"amount": 50000}, "isActivated": true, "isExpired": false}
        ])),
        ("POST", "/promo/giftcodes/SPRING-1/use") => ok(&json!({
            "amount": 0, "grantedBonus": {"id": 33, "typeSlug": "discount", "payload": {"value": 0.15}}
        })),
        ("GET", "/domains/record-types") => ok(&json!({"items": [
            {"name": "A", "description": "Address record, matching between name and IP address."},
            {"name": "CAA", "description": "Certification authority authorization. Limits who issues certificates."}
        ]})),
        ("GET", "/referral-programs") => ok(&json!({
            "id": 1, "code": "owner77", "percent": 0.15, "monthlyEarned": 12000,
            "total": {"registrations": 5, "activeReferrals": 2, "earned": 98000, "pendingReward": 1500}
        })),
        ("GET", "/referral-programs/tiers") => {
            ok(&json!({"tiers": [{"volume": 0, "percent": 0.15}, {"volume": 1000000, "percent": 0.2}]}))
        }
        ("GET", "/referral-programs/daily-stats") => ok(&json!({"items": [
            {"date": "2026-12-19", "earned": 3000}, {"date": "2026-12-20", "earned": 12000}
        ]})),
        ("GET", "/referral-programs/history") => list(json!([
            {"id": 51, "action": "payment", "targetId": "service:2", "earned": 4500, "createdAt": "2026-12-20T10:00:00Z", "email": "fr*****@ex***.invalid"}
        ])),
        ("GET", "/system/alerts") => ok(&json!([
            {"id": 1, "slots": ["home", "service"], "title": "Maintenance in Vienna", "body": "<p>Router works on 22 Dec</p>"},
            {"id": 2, "slots": ["home"], "title": "Promo", "body": "x", "metadata": {"advertisement": {"promoCode": "A"}}},
            {"id": 3, "slots": ["support"], "title": "nodata", "body": "nodata"}
        ])),
        ("POST", "/services/1/goto") => ok(&json!({"link": "https://panel.example.invalid/sso"})),
        ("POST", "/api-keys") => ok(&json!({"id": 16, "name": "deploy", "token": "tok-0123456789"})),
        _ => ok(&json!({})),
    }
}

struct Harness {
    app: App,
    rx: UnboundedReceiver<Msg>,
    mock: Mock,
}

async fn harness(handler: fn(&Req, usize) -> (u16, String)) -> Harness {
    let mock = Mock::start(handler).await;
    let mut cfg = Config::load_from(&temp_path("tui")).unwrap();
    cfg.base_url = Some(mock.url.clone());
    let (tx, rx) = unbounded_channel();
    let app = App::new(cfg, "default".into(), Some("key".into()), false, tx);
    let mut h = Harness { app, rx, mock };
    h.settle().await;
    h
}

impl Harness {
    async fn settle(&mut self) {
        while let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(300), self.rx.recv()).await {
            self.app.handle(m);
        }
    }

    fn key(&mut self, code: KeyCode) {
        self.app.handle(Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)));
    }

    fn ctrl(&mut self, c: char) {
        self.app.handle(Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)));
    }

    fn chars(&mut self, s: &str) {
        for c in s.chars() {
            self.key(KeyCode::Char(c));
        }
    }

    fn screen(&mut self) -> String {
        self.screen_sized(150, 80)
    }

    fn screen_sized(&mut self, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        let buf = t.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn goto(&mut self, s: Section) {
        self.app.set_section(s);
        self.app.focus = Focus::Content;
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(dir) = self.app.cfg.file().parent() {
            std::fs::remove_dir_all(dir).ok();
        }
    }
}

#[tokio::test]
async fn loads_only_active_tab_and_counters() {
    let mut h = harness(routes).await;
    for p in [
        "/accounts/me",
        "/services",
        "/services/expiring",
        "/support/tickets",
        "/notifications",
        "/domains",
        "/services/ssh-keys",
        "/billing/transactions",
        "/api-keys",
        "/sessions",
    ] {
        assert_eq!(h.mock.count("GET", p), 1, "{p}");
    }
    h.goto(Section::Finance);
    h.settle().await;
    assert_eq!(h.mock.count("GET", "/billing/transactions"), 1);
    h.goto(Section::Overview);
    h.goto(Section::Finance);
    h.settle().await;
    assert_eq!(h.mock.count("GET", "/billing/transactions"), 1);
    h.app.last_refresh = None;
    h.app.on_tick();
    h.settle().await;
    assert_eq!(h.mock.count("GET", "/billing/transactions"), 2);
    assert_eq!(h.mock.count("GET", "/sessions"), 1);
    assert_eq!(h.mock.count("GET", "/support/tickets"), 1);
    h.app.last_counters = None;
    h.app.on_tick();
    h.settle().await;
    assert_eq!(h.mock.count("GET", "/sessions"), 2);
}

fn failing_tickets(r: &Req, hit: usize) -> (u16, String) {
    if r.path == "/support/tickets" { (500, r#"{"error":"boom","message":"down"}"#.into()) } else { routes(r, hit) }
}

#[tokio::test]
async fn background_errors_stay_out_of_status_line() {
    let mut h = harness(failing_tickets).await;
    h.goto(Section::Services(None));
    h.app.status = None;
    h.app.refresh_all();
    h.settle().await;
    assert!(h.app.status.is_none(), "{:?}", h.app.status);
    assert!(h.app.log.iter().any(|e| e.level == Level::Error && e.text.contains("down")));
    h.goto(Section::Tickets);
    h.settle().await;
    let (text, level, _) = h.app.status.clone().unwrap();
    assert_eq!(level, Level::Error);
    assert!(text.contains("down"));
}

#[tokio::test]
async fn renders_every_section() {
    let mut h = harness(routes).await;
    for s in h.app.nav_sections() {
        h.goto(s.clone());
        let _ = h.screen();
    }
    for s in
        [Section::Domains(DomainKind::Added), Section::SshKeys, Section::Finance, Section::ApiKeys, Section::Sessions]
    {
        h.goto(s);
        h.settle().await;
    }
    h.goto(Section::Overview);
    let screen = h.screen();
    assert!(screen.contains("6 261.50 ₽"), "{screen}");
    assert!(screen.contains("Owner Name"));
    assert!(screen.contains("Expiring soon"));
    for needle in
        ["Per month", "Services by category", "Recent payments", "Latest notifications", "1 purchased · 1 added"]
    {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    assert!(screen.lines().last().unwrap().starts_with(" \u{f0e4} OVERVIEW  "), "{screen}");
    assert!(screen.contains("╭ Aéza ") && !screen.contains("aeza [") && !screen.contains("● active  │"), "{screen}");
    h.goto(Section::Services(None));
    let screen = h.screen();
    assert!(screen.contains("VIEs-2") && screen.contains("Storage VPS 1"), "{screen}");
    assert!(screen.contains("01.01.2099 · in"));
    assert!(screen.contains("10.20.30.40"));
    assert!(screen.contains("? help") && screen.contains("↻ "));
    let status = screen.lines().last().unwrap().to_string();
    assert!(status.contains(" SERVICES  All "), "{status}");
    for (s, needle) in [
        (Section::Domains(DomainKind::Added), "example.invalid"),
        (Section::SshKeys, "laptop"),
        (Section::Finance, "-450.00 ₽"),
        (Section::Tickets, "Help"),
        (Section::Notifications, "Invoice"),
        (Section::ApiKeys, "10.9.9.9"),
        (Section::Sessions, "Firefox"),
        (Section::Settings, "Binary SHA-256"),
    ] {
        h.goto(s);
        let screen = h.screen();
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    let groups = h.app.nav_sections();
    assert!(groups.contains(&Section::Services(Some("storage".into()))));
    h.goto(Section::Services(Some("storage".into())));
    assert_eq!(h.app.items(), vec![Item::Service(2)]);
}

#[tokio::test]
async fn service_detail_shows_units_and_hides_secrets() {
    let mut h = harness(routes).await;
    h.goto(Section::Services(None));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.detail.as_ref().map(|d| d.kind), Some(DetailKind::Service(1)));
    h.settle().await;
    let screen = h.screen();
    assert!(screen.contains("4 GB"), "{screen}");
    assert!(screen.contains("1 Gbit/s"));
    assert!(screen.contains("nightly"));
    assert!(screen.contains("gw 10.20.30.1"));
    assert!(!screen.contains("TopSecret99"));
    assert_eq!(h.app.detail.as_ref().unwrap().title, "web-1");
    let status = h.screen().lines().last().unwrap().to_string();
    assert!(status.contains(" SERVICES  All  web-1 "), "{status}");
    h.key(KeyCode::Char('s'));
    assert!(h.screen().contains("TopSecret99"));
    h.key(KeyCode::Char('s'));
    let model = super::detail::build(&h.app, 80).unwrap();
    let pos = model.focusables().iter().position(|f| model.row(*f).is_some_and(|r| r.secret)).unwrap();
    h.app.detail.as_mut().unwrap().cursor = pos;
    h.key(KeyCode::Char('y'));
    let (text, _, _) = h.app.status.clone().unwrap();
    assert!(!text.contains("TopSecret99"), "{text}");
    assert!(h.app.clipboard_left().is_some());
    h.app.clip_clear_at = Some(std::time::Instant::now());
    h.app.on_tick();
    assert!(h.app.clip_clear_at.is_none());
    h.key(KeyCode::Char('a'));
    assert!(matches!(h.app.overlay, Some(Overlay::Menu(_))));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Esc);
    assert!(h.app.detail.is_none());
}

#[tokio::test]
async fn streamer_mode_masks_and_hold_reveals() {
    let mut h = harness(routes).await;
    h.app.cfg.streamer_mode = true;
    h.goto(Section::Services(None));
    let screen = h.screen();
    for secret in ["10.20.30.40", "Owner Name", "6 261.50", "default"] {
        assert!(!screen.contains(secret), "{secret} leaked\n{screen}");
    }
    assert!(screen.contains("STREAM"));
    h.key(KeyCode::Char('v'));
    assert!(h.app.revealing());
    let screen = h.screen();
    assert!(screen.contains("10.20.30.40"));
    assert!(screen.contains("REVEAL"));
    h.app.handle(Msg::Key(KeyEvent::new_with_kind(KeyCode::Char('v'), KeyModifiers::NONE, KeyEventKind::Release)));
    assert!(!h.app.revealing());
    h.app.key_release = true;
    h.key(KeyCode::Char('v'));
    assert!(h.app.revealing());
    h.key(KeyCode::Char('y'));
    let (text, _, _) = h.app.status.clone().unwrap();
    assert!(text.contains("10.20.30.40"));
    h.app.reveal_until = None;
    h.key(KeyCode::Char('y'));
    let (text, _, _) = h.app.status.clone().unwrap();
    assert!(!text.contains("10.20.30.40"), "{text}");
}

#[tokio::test]
async fn keyboard_modes_and_navigation() {
    let mut h = harness(routes).await;
    h.app.focus = Focus::Sidebar;
    h.key(KeyCode::Char('j'));
    assert_eq!(h.app.section, Section::Services(None));
    h.key(KeyCode::Down);
    assert_eq!(h.app.section, Section::Services(Some("vps".into())));
    h.key(KeyCode::Down);
    assert_eq!(h.app.section, Section::Services(Some("dedicated".into())));
    h.key(KeyCode::Char('G'));
    assert_eq!(h.app.section, Section::Settings);
    h.key(KeyCode::Char('g'));
    assert_eq!(h.app.section, Section::Overview);
    h.key(KeyCode::Up);
    assert_eq!(h.app.section, Section::Settings);
    h.app.cfg.keys = KeyMode::Arrows;
    h.key(KeyCode::Char('j'));
    assert_eq!(h.app.section, Section::Settings);
    h.app.cfg.keys = KeyMode::Vim;
    h.key(KeyCode::Down);
    assert_eq!(h.app.section, Section::Settings);
    h.key(KeyCode::Char('l'));
    assert_eq!(h.app.focus, Focus::Content);
    h.key(KeyCode::Char('j'));
    assert_eq!(h.app.selected_item(), Some(Item::Setting(Setting::Keys)));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.cfg.keys, KeyMode::Both);
    let saved = Config::load_from(&h.app.cfg.file()).unwrap();
    assert_eq!(saved.keys, KeyMode::Both);
    h.key(KeyCode::Char('h'));
    assert_eq!(h.app.focus, Focus::Sidebar);

    h.goto(Section::Services(None));
    h.key(KeyCode::Down);
    assert_eq!(h.app.selected_item(), Some(Item::Service(2)));
    h.key(KeyCode::Up);
    assert_eq!(h.app.selected_item(), Some(Item::Service(1)));
    h.key(KeyCode::Char('/'));
    h.chars("store");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.items(), vec![Item::Service(2)]);
    h.key(KeyCode::Esc);
    assert!(h.app.filter.is_empty());

    h.key(KeyCode::Char('?'));
    assert!(h.screen().contains("hold — reveal hidden data"));
    h.key(KeyCode::Esc);
    h.ctrl('k');
    h.chars("billing");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.section, Section::Finance);
    h.key(KeyCode::Char('L'));
    assert!(matches!(h.app.overlay, Some(Overlay::Log)));
    let _ = h.screen();
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('q'));
    assert!(!h.app.quit);
    assert!(h.screen().contains("Quit azc?"));
    h.key(KeyCode::Char('n'));
    assert!(h.app.overlay.is_none() && !h.app.quit);
    h.key(KeyCode::Char('q'));
    h.key(KeyCode::Char('y'));
    assert!(h.app.quit);
    h.app.quit = false;
    h.app.cfg.confirm_quit = false;
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit && h.app.overlay.is_none());
}

#[tokio::test]
async fn info_overlays_for_rows() {
    let mut h = harness(routes).await;
    for (section, title) in [(Section::Finance, "Transaction"), (Section::Notifications, "05")] {
        h.goto(section);
        h.settle().await;
        h.key(KeyCode::Enter);
        let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no info") };
        assert!(info.title.contains(title) || !info.rows.is_empty());
        let _ = h.screen();
        h.key(KeyCode::Char('j'));
        h.key(KeyCode::Char('y'));
        h.key(KeyCode::Esc);
    }
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/notifications/12/read"), 1);
}

#[tokio::test]
async fn ctl_and_reinstall_flows() {
    let mut h = harness(routes).await;
    actions::trigger(&mut h.app, Action::Ctl { id: 1, kind: Ctl::Restart, force: false });
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    let _ = h.screen();
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/services/1/ctl/restart"), 1);
    assert!(h.app.fast_until.is_some());

    actions::trigger(&mut h.app, Action::Reinstall(1));
    assert!(matches!(h.app.overlay, Some(Overlay::Loading(..))));
    let _ = h.screen();
    h.settle().await;
    assert!(matches!(h.app.overlay, Some(Overlay::Form(_))));
    let _ = h.screen();
    h.ctrl('s');
    let Some(Overlay::Confirm(c)) = &h.app.overlay else { panic!("no confirm") };
    assert_eq!(c.typed.as_deref(), Some("web-1"));
    h.key(KeyCode::Enter);
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    h.chars("web-1");
    let _ = h.screen();
    h.key(KeyCode::Enter);
    h.settle().await;
    let body = h.mock.last("POST", "/services/1/reinstall").unwrap().json();
    assert_eq!(body["os"], "ubuntu-24.04");
    assert_eq!(body["sshKeyIds"], json!([3]));
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no info") };
    let password = info.rows[0].value.clone();
    assert!(info.rows[0].secret);
    h.key(KeyCode::Char('y'));
    let (text, _, _) = h.app.status.clone().unwrap();
    assert!(!text.contains(&password));
    assert!(h.app.clip_clear_at.is_some());

    actions::trigger(&mut h.app, Action::Prolong(1));
    h.settle().await;
    assert!(matches!(h.app.overlay, Some(Overlay::Form(_))));
    h.ctrl('s');
    let Some(Overlay::Confirm(c)) = &h.app.overlay else { panic!("no confirm") };
    assert!(c.lines.iter().any(|l| l.contains("450.00")));
    h.key(KeyCode::Char('n'));
    assert!(h.app.overlay.is_none());
}

#[tokio::test]
async fn domain_ticket_and_ssh_flows() {
    let mut h = harness(routes).await;
    h.goto(Section::Domains(DomainKind::Added));
    h.key(KeyCode::Enter);
    h.settle().await;
    assert!(h.screen().contains("10.20.30.40  (TTL 3600)"));
    h.key(KeyCode::Char('n'));
    assert!(matches!(h.app.overlay, Some(Overlay::Form(_))));
    h.app.handle(Msg::Paste("10.0.0.1".into()));
    h.key(KeyCode::Tab);
    h.key(KeyCode::Tab);
    h.app.handle(Msg::Paste("10.0.0.1".into()));
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.mock.last("POST", "/domains/4/records").unwrap().json()["content"], "10.0.0.1");

    actions::trigger(&mut h.app, Action::RecordMenu { domain: 4, record: 8 });
    assert!(matches!(h.app.overlay, Some(Overlay::Menu(_))));
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.last("PATCH", "/domains/4/records/8").unwrap().json(), json!({"isEnabled": false}));

    h.goto(Section::Tickets);
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/support/tickets/11/read"), 1);
    assert!(h.screen().contains("Hello"));
    actions::trigger(&mut h.app, Action::TicketReply(11));
    h.app.handle(Msg::Paste("thanks".into()));
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.mock.last("POST", "/support/tickets/11/messages").unwrap().json(), json!({"body": "thanks"}));

    h.goto(Section::SshKeys);
    h.key(KeyCode::Char('d'));
    let _ = h.screen();
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(h.mock.count("DELETE", "/services/ssh-keys/3"), 1);
    h.key(KeyCode::Enter);
    let _ = h.screen();
}

#[tokio::test]
async fn first_run_asks_for_key_and_saves_profile() {
    let mock = Mock::start(routes).await;
    let mut cfg = Config::load_from(&temp_path("first")).unwrap();
    cfg.base_url = Some(mock.url.clone());
    let (tx, mut rx) = unbounded_channel();
    let mut app = App::new(cfg, "default".into(), None, false, tx);
    assert!(app.client.is_none());
    assert!(matches!(app.overlay, Some(Overlay::Form(_))));
    app.handle(Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
    app.handle(Msg::Key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)));
    app.handle(Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
    app.handle(Msg::Paste("abcdefghijklmnop".into()));
    app.handle(Msg::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)));
    assert!(app.client.is_some());
    while let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(300), rx.recv()).await {
        app.handle(m);
    }
    assert!(app.data.account.data.is_some());
    let saved = Config::load_from(&app.cfg.file()).unwrap();
    assert_eq!(saved.api_key("default").as_deref(), Some("abcdefghijklmnop"));
    assert_eq!(saved.site("default"), Site::Ru);
    assert_eq!(app.site().panel(), "my.aeza.ru");
    std::fs::remove_dir_all(app.cfg.file().parent().unwrap()).ok();
}

#[tokio::test]
async fn update_states() {
    let mut h = harness(routes).await;
    let rel = Release { tag_name: "v99.0.0".into() };
    h.app.handle(Msg::Update(UpdateMsg::Checked(Ok(rel.clone()))));
    assert_eq!(h.app.update, UpdateState::Available(rel));
    let screen = h.screen();
    assert!(!screen.contains("available"), "{screen}");
    assert!(screen.lines().any(|l| l.contains("SETTINGS") && l.contains("⬆ new")), "{screen}");
    h.goto(Section::Settings);
    assert!(h.screen().contains("copy update command"));
    super::settings::activate(&mut h.app, Setting::Update);
    let (text, _, _) = h.app.status.clone().unwrap();
    assert!(text.contains("update command copied"), "{text}");
    let old = Release { tag_name: "v0.0.1".into() };
    h.app.handle(Msg::Update(UpdateMsg::Checked(Ok(old))));
    assert_eq!(h.app.update, UpdateState::Latest("v0.0.1".into()));
    h.app.handle(Msg::Update(UpdateMsg::Checked(Err("offline".into()))));
    assert_eq!(h.app.update, UpdateState::Failed("offline".into()));
    h.app.handle(Msg::Update(UpdateMsg::BinaryHash(Ok("abc123".into()))));
    let screen = h.screen();
    assert!(screen.contains("abc123"));
    assert!(screen.contains("offline"));
}

#[tokio::test]
async fn settings_toggles() {
    let mut h = harness(routes).await;
    h.goto(Section::Settings);
    for s in Setting::ALL {
        if !matches!(s, Setting::Update | Setting::ApiKey | Setting::Profile) {
            super::settings::activate(&mut h.app, s);
        }
    }
    assert_eq!(h.app.cfg.keys, KeyMode::Arrows);
    let screen = h.screen();
    for g in ["INTERFACE", "CONNECTION", "ACCOUNT", "ABOUT"] {
        assert!(screen.contains(g), "{g}\n{screen}");
    }
    assert!(h.app.cfg.streamer_mode);
    assert!(!h.app.cfg.confirm_quit);
    assert_eq!(h.app.cfg.refresh_secs, 60);
    super::settings::activate(&mut h.app, Setting::Profile);
    assert!(matches!(h.app.overlay, Some(Overlay::Menu(_))));
    h.key(KeyCode::Esc);
    super::settings::activate(&mut h.app, Setting::ApiKey);
    assert!(matches!(h.app.overlay, Some(Overlay::Form(_))));
    h.key(KeyCode::Esc);
    assert!(!h.app.data.loading(Source::Account));
}

#[tokio::test]
async fn sidebar_shows_category_icons_and_all_counters() {
    let mut h = harness(routes).await;
    let screen = h.screen();
    for needle in [
        "\u{f0e4} OVERVIEW",
        "\u{f233} SERVICES",
        "\u{f0ac} DOMAINS",
        "\u{f007} ACCOUNT",
        "\u{f013} SETTINGS",
        "  ● Virtual servers",
        "● Billing",
    ] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    let line = |name: &str| screen.lines().find(|l| l.contains(name)).unwrap_or_default().to_string();
    assert!(line("● Sessions").contains(" 2 "), "{}", line("● Sessions"));
    assert!(line("● API keys").contains(" 1 "));
    assert!(line("● Tickets").contains("1 ●1"), "{}", line("● Tickets"));
    assert!(line("● Notifications").contains("1 ●1"));
}

#[tokio::test]
async fn narrow_detail_collapses_actions() {
    let mut h = harness(routes).await;
    h.goto(Section::Services(None));
    h.key(KeyCode::Enter);
    h.settle().await;
    let screen = h.screen_sized(90, 45);
    assert!(!h.app.detail_wide);
    assert!(screen.contains("▸ Actions ("), "{screen}");
    assert!(!screen.contains("Hard reset"));
    assert!(screen.contains("Ubuntu") || screen.contains("OS"));
    h.key(KeyCode::Enter);
    assert!(h.app.detail.as_ref().unwrap().actions_open);
    let screen = h.screen_sized(90, 45);
    assert!(screen.contains("▾ Actions ("));
    assert!(screen.contains("Hard reset"));
    h.key(KeyCode::Down);
    h.key(KeyCode::Enter);
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('g'));
    h.key(KeyCode::Enter);
    assert!(!h.app.detail.as_ref().unwrap().actions_open);
}

#[tokio::test]
async fn credentials_hold_username_and_os_is_pretty() {
    let mut h = harness(routes).await;
    h.goto(Section::Services(None));
    h.key(KeyCode::Enter);
    h.settle().await;
    let screen = h.screen();
    assert!(screen.contains("Ubuntu 24.04"), "{screen}");
    let creds = screen.split("Credentials").nth(1).unwrap_or_default();
    assert!(creds.contains("Username") && creds.contains("root"), "{screen}");
    let params = screen.split("Parameters").nth(1).unwrap_or_default();
    let params = params.split("Credentials").next().unwrap_or_default();
    assert!(!params.contains("root"));
}

#[tokio::test]
async fn service_page_groups_info_without_duplicates() {
    let mut h = harness(routes).await;
    h.goto(Section::Services(None));
    h.key(KeyCode::Enter);
    h.settle().await;
    let screen = h.screen();
    let at = |needle: &str| screen.find(needle).unwrap_or_else(|| panic!("{needle}\n{screen}"));
    assert!(
        at("General") < at("Resources") && at("Resources") < at("Network") && at("Network") < at("Load, last hour")
    );
    assert!(screen.contains("web-1 #1"), "{screen}");
    assert_eq!(screen.matches("10.20.30.40").count(), 1, "{screen}");
    assert_eq!(screen.matches("2a0e::1").count(), 1);
    assert!(screen.contains("Austria, Vienna (AT)"));
    assert!(screen.contains("VIEs-2 · VPS"));
    let resources = &screen[at("Resources")..at("Network")];
    for needle in ["2 vCPU", "4 GB", "60 GB", "Ubuntu 24.04"] {
        assert!(resources.contains(needle), "{needle}\n{resources}");
    }
    assert!(!resources.contains("Gbit/s"));
    let network = &screen[at("Network")..at("Load, last hour")];
    for needle in ["Channel", "1 Gbit/s", "IPv6", "web-1.example.invalid"] {
        assert!(network.contains(needle), "{needle}\n{network}");
    }
    assert!(screen.contains("now 3.0%"));
    assert!(screen.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c)));
    assert!(screen[at("Other")..].contains("panel"));
    assert!(!screen.contains("Parameters"));
}

#[tokio::test]
async fn services_use_fixed_categories_and_lists_are_tables() {
    let mut h = harness(routes).await;
    let sections = h.app.nav_sections();
    for key in ["vps", "dedicated", "enterprise", "storage", "license"] {
        assert!(sections.contains(&Section::Services(Some(key.into()))), "{key}");
    }
    assert!(!sections.contains(&Section::Services(Some("other".into()))));
    let screen = h.screen();
    assert!(!screen.contains("NETWORK") && !screen.contains("Выдел") && !screen.contains("Виртуал"), "{screen}");
    let line = |name: &str| screen.lines().find(|l| l.contains(name)).unwrap_or_default().to_string();
    assert!(line("● Virtual servers").contains(" 1 "), "{screen}");
    assert!(line("● Storage VPS").contains(" 1 "));
    assert!(line("● Enterprise servers").contains(" 0 "));
    assert!(line("● ISPmanager licenses").contains(" 0 "));
    let all: Vec<&str> = screen.lines().filter(|l| l.contains("● All ")).collect();
    assert_eq!(all.len(), 2, "{screen}");
    assert_eq!(all[0].find('●'), line("● Virtual servers").find('●'));
    assert!(all[0].contains(" 2 ") && all[1].contains(" 2 "));
    let order: Vec<usize> = [
        "\u{f0e4} OVERVIEW",
        "\u{f233} SERVICES",
        "\u{f0ac} DOMAINS",
        "● Purchased",
        "● Added",
        "\u{f007} ACCOUNT",
        "\u{f013} SETTINGS",
    ]
    .iter()
    .map(|n| screen.find(n).unwrap_or_else(|| panic!("{n}\n{screen}")))
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{screen}");
    h.goto(Section::Services(Some("storage".into())));
    assert_eq!(h.app.items(), vec![Item::Service(2)]);
    let status = h.screen().lines().last().unwrap().to_string();
    assert!(status.contains(" SERVICES  Storage VPS "), "{status}");
    h.goto(Section::Services(None));
    let screen = h.screen();
    for col in ["ID", "Name", "Status", "Plan", "Loc", "Paid until", "Virtual servers 1", "Storage VPS 1"] {
        assert!(screen.contains(col), "{col}\n{screen}");
    }
    h.goto(Section::Domains(DomainKind::Added));
    assert!(h.screen().contains("Nameservers"));
    h.goto(Section::SshKeys);
    assert!(h.screen().contains("New servers"));
}

#[tokio::test]
async fn domains_category_has_all_purchased_and_added() {
    let mut h = harness(routes).await;
    h.goto(Section::Services(None));
    assert!(!h.app.items().contains(&Item::Service(6)));
    h.goto(Section::Domains(DomainKind::All));
    h.settle().await;
    assert_eq!(h.app.items(), vec![Item::Service(6), Item::Domain(4)]);
    let screen = h.screen();
    for needle in ["Purchased 1", "Added 1", "Auto-renewal", "Nameservers", "shop.invalid", "example.invalid"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    let status = screen.lines().last().unwrap().to_string();
    assert!(status.contains(" DOMAINS  All "), "{status}");
    h.goto(Section::Domains(DomainKind::Purchased));
    assert_eq!(h.app.items(), vec![Item::Service(6)]);
    let screen = h.screen();
    assert!(screen.contains("shop.invalid") && screen.contains("Auto-renewal"), "{screen}");
    h.goto(Section::Domains(DomainKind::Added));
    h.settle().await;
    assert_eq!(h.app.items(), vec![Item::Domain(4)]);
    h.app.focus = Focus::Sidebar;
    h.key(KeyCode::Up);
    assert_eq!(h.app.section, Section::Domains(DomainKind::Purchased));
    h.key(KeyCode::Up);
    assert_eq!(h.app.section, Section::Domains(DomainKind::All));
}

#[tokio::test]
async fn overview_cards_scroll_on_narrow_screens() {
    let mut h = harness(routes).await;
    h.goto(Section::Overview);
    h.settle().await;
    let screen = h.screen_sized(80, 30);
    assert!(screen.contains("Balance") && screen.contains("Expiring soon"), "{screen}");
    assert!(!screen.contains("Email"), "{screen}");
    h.app.focus = Focus::Content;
    for _ in 0..12 {
        h.key(KeyCode::PageDown);
    }
    let screen = h.screen_sized(80, 30);
    assert!(screen.contains("Email"), "{screen}");
    let wide = h.screen_sized(200, 60);
    for needle in ["Recent payments", "Latest notifications", "Services by category", "Email"] {
        assert!(wide.contains(needle), "{needle}\n{wide}");
    }
    assert_eq!(h.app.overview_scroll, 0);
    h.key(KeyCode::Down);
    h.key(KeyCode::Up);
    h.key(KeyCode::PageUp);
}

#[tokio::test]
async fn unicode_icons_setting() {
    let mut h = harness(routes).await;
    h.goto(Section::Settings);
    assert!(h.screen().contains("Nerd Font"));
    super::settings::activate(&mut h.app, Setting::Icons);
    assert_eq!(h.app.cfg.icons, crate::config::Icons::Unicode);
    let screen = h.screen();
    assert!(
        screen.contains("⚙ SETTINGS") && screen.contains("◉ ACCOUNT") && screen.contains("plain Unicode"),
        "{screen}"
    );
}

#[tokio::test]
async fn stale_replies_and_shortcuts() {
    let mut h = harness(routes).await;
    let before = h.app.data.services.list().len();
    assert!(before > 0);
    let stale = Msg::Loaded(Source::Services, Ok(super::app::Loaded::Services(Vec::new())));
    h.app.handle(Msg::Scoped(h.app.generation + 1, Box::new(stale)));
    assert_eq!(h.app.data.services.list().len(), before);

    h.goto(Section::Services(Some("storage".into())));
    h.app.fetch(Source::Services);
    h.settle().await;
    assert_eq!(h.app.section, Section::Services(Some("storage".into())));

    h.goto(Section::Services(None));
    h.key(KeyCode::Char('/'));
    h.ctrl('p');
    assert!(h.app.filter.is_empty());
    h.key(KeyCode::Esc);

    h.app.set_section(Section::Overview);
    h.app.focus = Focus::Sidebar;
    h.key(KeyCode::Enter);
    assert_eq!(h.app.focus, Focus::Content);

    h.key(KeyCode::Char('q'));
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit);
}

#[tokio::test]
async fn api_keys_sessions_and_ssh_edit() {
    let mut h = harness(routes).await;
    h.goto(Section::ApiKeys);
    h.settle().await;
    h.key(KeyCode::Enter);
    assert_eq!(h.app.detail.as_ref().map(|d| d.kind), Some(DetailKind::ApiKey(13)));
    let screen = h.screen();
    assert!(screen.contains("Disable") && screen.contains("Delete key"), "{screen}");

    actions::trigger(&mut h.app, Action::ApiKeyActive { id: 13, on: false });
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert!(h.mock.last("PATCH", "/api-keys/13").is_some_and(|r| r.body.contains("\"isActive\":false")));

    actions::trigger(&mut h.app, Action::DeleteApiKey(13));
    h.key(KeyCode::Enter);
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    h.chars("ci");
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("DELETE", "/api-keys/13"), 1);
    assert!(h.app.detail.is_none());

    actions::trigger(&mut h.app, Action::NewApiKey);
    h.chars("deploy");
    h.key(KeyCode::Tab);
    h.chars("10.0.0.1, 10.1.0.0/16");
    h.ctrl('s');
    h.settle().await;
    let body = h.mock.last("POST", "/api-keys").map(|r| r.body).unwrap_or_default();
    assert!(body.contains("10.1.0.0/16") && body.contains("deploy"), "{body}");
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("token not shown") };
    assert!(info.rows.iter().any(|r| r.secret && r.value == "tok-0123456789"));
    h.key(KeyCode::Esc);

    h.goto(Section::Sessions);
    h.settle().await;
    h.key(KeyCode::Enter);
    assert_eq!(h.app.detail.as_ref().map(|d| d.kind), Some(DetailKind::Session(14)));
    let screen = h.screen();
    assert!(!screen.contains("Close session") && screen.contains("Close all other sessions"), "{screen}");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Down);
    h.key(KeyCode::Char('d'));
    h.key(KeyCode::Char('y'));
    actions::trigger(&mut h.app, Action::CloseOtherSessions);
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(h.mock.count("DELETE", "/sessions/15"), 1);
    assert_eq!(h.mock.count("DELETE", "/sessions/other"), 1);

    actions::trigger(&mut h.app, Action::EditSshKey(3));
    h.chars("-2");
    h.ctrl('s');
    h.settle().await;
    let body = h.mock.last("PATCH", "/services/ssh-keys/3").map(|r| r.body).unwrap_or_default();
    assert!(body.contains("laptop-2") && body.contains("autoAssign"), "{body}");
}

#[tokio::test]
async fn domain_lifecycle() {
    let mut h = harness(routes).await;
    h.goto(Section::Domains(DomainKind::Added));
    h.settle().await;
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.app.detail.as_ref().map(|d| d.kind), Some(DetailKind::Domain(4)));
    let screen = h.screen();
    assert!(screen.contains("ns1.aeza.invalid") && screen.contains("Delete domain"), "{screen}");

    actions::trigger(&mut h.app, Action::VerifyDomain(4));
    actions::trigger(&mut h.app, Action::CheckDelegation(4));
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/domains/4/verify"), 1);
    assert!(h.mock.last("POST", "/domains/check-delegation").is_some_and(|r| r.body.contains("example.invalid")));
    assert_eq!(h.mock.count("POST", "/domains/4/schedule-ns-check"), 1);
    assert!(h.app.log.iter().any(|l| l.text.contains("not verified yet")));

    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('n'));
    h.chars("New.Invalid.");
    h.ctrl('s');
    h.settle().await;
    assert!(h.mock.last("POST", "/domains").is_some_and(|r| r.body.contains("\"new.invalid\"")));
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no steps") };
    assert!(info.rows.iter().any(|r| r.value == "_verify.new.invalid"));
    assert!(info.rows.iter().any(|r| r.value.contains("ns2.aeza.invalid")));
    h.key(KeyCode::Esc);

    h.key(KeyCode::Char('d'));
    h.chars("example.invalid");
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("DELETE", "/domains/4"), 1);
}

#[tokio::test]
async fn ipv4_ptr_main_and_ipv6() {
    let mut h = harness(routes).await;
    h.app.open_detail(DetailKind::Service(1));
    h.settle().await;
    let screen = h.screen();
    for needle in ["IPv4 (main)", "PTR", "mx.example.invalid", "gw 2a0e::ff", "2a0e::2"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }

    actions::trigger(&mut h.app, Action::IpMenu { id: 1, key: "a1".into() });
    let Some(Overlay::Menu(m)) = &h.app.overlay else { panic!("no menu") };
    assert!(!m.items.iter().any(|(l, _)| l == "Make main"));
    actions::trigger(&mut h.app, Action::IpMenu { id: 1, key: "a2".into() });
    let Some(Overlay::Menu(m)) = &h.app.overlay else { panic!("no menu") };
    assert!(m.items.iter().any(|(l, _)| l == "Make main"));
    h.app.overlay = None;

    actions::trigger(&mut h.app, Action::EditPtr { id: 1, key: "a2".into() });
    h.ctrl('u');
    h.chars("smtp.example.invalid");
    h.ctrl('s');
    actions::trigger(&mut h.app, Action::MakeMainIp { id: 1, key: "a2".into() });
    h.key(KeyCode::Char('y'));
    h.settle().await;
    let ptr = h.mock.last("POST", "/services/1/networks/ipv4/a2/edit-ptr").map(|r| r.body).unwrap_or_default();
    assert!(ptr.contains("smtp.example.invalid"), "{ptr}");
    assert_eq!(h.mock.count("POST", "/services/1/networks/ipv4/a2/make-main"), 1);
}

#[tokio::test]
async fn backup_settings() {
    let mut h = harness(routes).await;
    h.app.open_detail(DetailKind::Service(1));
    h.settle().await;
    let screen = h.screen();
    assert!(screen.contains("every Tuesday · keep 3"), "{screen}");
    let labels: Vec<String> =
        actions::service_actions(h.app.service_view(1).unwrap()).into_iter().map(|(l, ..)| l).collect();
    for l in ["Backup schedule", "Remove backup schedule", "Disable backups"] {
        assert!(labels.iter().any(|x| x == l), "{l}: {labels:?}");
    }

    actions::trigger(&mut h.app, Action::BackupSchedule(1));
    h.ctrl('s');
    actions::trigger(&mut h.app, Action::DeleteBackupSchedule(1));
    h.key(KeyCode::Char('y'));
    actions::trigger(&mut h.app, Action::SetBackups { id: 1, on: false });
    h.key(KeyCode::Char('y'));
    h.settle().await;
    let body = h.mock.last("POST", "/services/1/backups/schedule").map(|r| r.body).unwrap_or_default();
    assert!(body.contains("\"weekly\"") && body.contains("\"weekDay\":2") && body.contains("\"limit\":3"), "{body}");
    assert_eq!(h.mock.count("DELETE", "/services/1/backups/schedule"), 1);
    assert_eq!(h.mock.count("POST", "/services/1/backups/disable"), 1);

    actions::trigger(&mut h.app, Action::SetBackups { id: 1, on: true });
    h.settle().await;
    let Some(Overlay::Confirm(c)) = &h.app.overlay else { panic!("no confirm") };
    assert!(c.lines.iter().any(|l| l.contains("99")), "{:?}", c.lines);
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert!(h.mock.last("POST", "/services/1/backups/enable").is_some_and(|r| r.body.contains("balance")));
}

#[tokio::test]
async fn new_ticket_with_category_and_rating() {
    let mut h = harness(routes).await;
    actions::trigger(&mut h.app, Action::NewTicket(Some(1)));
    h.settle().await;
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!(f.field("category").map(|c| c.options.len()), Some(1));
    h.key(KeyCode::Tab);
    h.chars("Hi");
    h.key(KeyCode::Tab);
    h.chars("Server is down");
    h.ctrl('s');
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("form closed on a short subject") };
    assert!(f.error.as_deref().is_some_and(|e| e.contains("3–64")));
    h.chars("!");
    h.ctrl('s');
    h.settle().await;
    let body = h.mock.last("POST", "/support/tickets").unwrap().json();
    assert_eq!(body["categoryId"], 21);
    assert_eq!(body["serviceId"], 1);
    assert_eq!(body["name"], "Hi!");

    actions::trigger(&mut h.app, Action::RateTicket(11));
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.mock.last("POST", "/support/tickets/11/rate").unwrap().json(), json!({"value": 4}));
}

#[tokio::test]
async fn bulk_renewal_and_panel_link() {
    let mut h = harness(routes).await;
    h.app.set_section(Section::Overview);
    h.app.focus = Focus::Content;
    h.app.fetch(Source::Expiring);
    h.settle().await;
    assert!(h.screen().contains("P renew all"));
    h.key(KeyCode::Char('P'));
    let Some(Overlay::Confirm(c)) = &h.app.overlay else { panic!("no confirm") };
    assert!(c.lines.iter().any(|l| l.contains("web-1")) && c.lines.iter().any(|l| l.contains("450.00")));
    h.key(KeyCode::Char('y'));
    h.settle().await;
    let body = h.mock.last("POST", "/services/prolong/bulk").unwrap().json();
    assert_eq!(body, json!({"method": "balance", "items": [{"serviceId": 1, "paymentTerm": "month", "count": 1}]}));

    actions::trigger(&mut h.app, Action::PanelLink(1));
    h.settle().await;
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no link") };
    assert!(info.rows.iter().any(|r| r.secret && r.value == "https://panel.example.invalid/sso"));
}

#[tokio::test]
async fn aeza_notices() {
    let mut h = harness(routes).await;
    h.app.set_section(Section::Overview);
    h.settle().await;
    let req = h.mock.last("GET", "/system/alerts").unwrap();
    assert!(req.query.contains("home") && req.query.contains("support"), "{}", req.query);
    let screen = h.screen();
    for needle in ["Aéza notices", "Maintenance in Vienna", "Router works on 22 Dec"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    assert!(!screen.contains("Promo") && !screen.contains("nodata"), "{screen}");
    h.app.open_detail(DetailKind::Service(1));
    h.settle().await;
    assert!(h.screen().contains("Aéza notice"));
    h.app.open_detail(DetailKind::Ticket(11));
    h.settle().await;
    assert!(!h.screen().contains("Maintenance in Vienna"));
}

#[tokio::test]
async fn price_breakdown_and_limits() {
    let mut h = harness(routes).await;
    h.app.open_detail(DetailKind::Service(1));
    h.settle().await;
    let screen = h.screen();
    for needle in ["plan 450.00", "IPv4 × 2 50.00", "discount −5.00", "Renewal price", "520.00"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    h.app.close_detail();
    h.goto(Section::Finance);
    h.settle().await;
    let screen = h.screen();
    for needle in ["Order limits", "3 / 10 used", "1 / ∞ used", "monthly"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
}

#[tokio::test]
async fn bonuses_and_promo_codes() {
    let mut h = harness(routes).await;
    h.goto(Section::Bonuses);
    h.settle().await;
    let screen = h.screen();
    for needle in ["−10% on orders, −5% on renewals", "lasts 7 d", "+500.00", "Enter — activate"] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    let line = screen.lines().find(|l| l.contains("● Bonuses")).unwrap_or_default();
    assert!(line.contains("2 ●1"), "{line}");

    h.key(KeyCode::Enter);
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/bonuses/31/activate"), 1);

    h.key(KeyCode::Char('n'));
    h.chars("SPRING-1");
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/promo/giftcodes/SPRING-1/use"), 1);
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no result") };
    assert!(info.rows.iter().any(|r| r.value == "−15% on everything"), "{:?}", info.rows);
}

#[tokio::test]
async fn ticket_attachments_reactions_and_response_time() {
    let mut h = harness(routes).await;
    h.goto(Section::Tickets);
    h.settle().await;
    assert!(h.screen().contains("Support replies in ~12 min"), "{}", h.screen());
    h.key(KeyCode::Enter);
    h.settle().await;
    let screen = h.screen();
    assert!(screen.contains("log.txt") && screen.contains("Like last reply"), "{screen}");

    actions::trigger(&mut h.app, Action::React { ticket: 11, message: 41, reaction: "like" });
    h.settle().await;
    assert_eq!(
        h.mock.last("PATCH", "/support/tickets/11/messages/41/reaction").unwrap().json(),
        json!({"reaction": "like"})
    );

    let dir = std::env::temp_dir().join(format!("azc-attach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    std::fs::write(&file, "hello").unwrap();

    actions::trigger(&mut h.app, Action::TicketReply(11));
    h.chars("see attached");
    h.key(KeyCode::Tab);
    h.chars("/nonexistent/azc.txt");
    h.ctrl('s');
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("form closed with a bad path") };
    assert!(f.error.as_deref().is_some_and(|e| e.contains("/nonexistent/azc.txt")));
    h.ctrl('u');
    h.chars(&file.display().to_string());
    h.ctrl('s');
    h.settle().await;
    let put = h.mock.last("PUT", "/storage/k1").unwrap();
    assert_eq!(put.body, "hello");
    assert!(put.header("x-api-key").is_none());
    assert_eq!(put.header("content-type"), Some("text/plain"));
    assert_eq!(h.mock.last("POST", "/files/save").unwrap().json(), json!({"key": "k1", "name": "note.txt"}));
    assert_eq!(
        h.mock.last("POST", "/support/tickets/11/messages").unwrap().json(),
        json!({"body": "see attached", "fileIds": [77]})
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn record_types_come_from_api() {
    let mut h = harness(routes).await;
    h.app.open_detail(DetailKind::Domain(4));
    h.settle().await;
    actions::trigger(&mut h.app, Action::AddRecord(4));
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    let types = &f.field("type").unwrap().options;
    assert_eq!(types.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["A", "CAA"]);
    assert_eq!(types[1].label, "CAA — Certification authority authorization");
    h.app.overlay = None;
    actions::trigger(&mut h.app, Action::EditRecord { domain: 4, record: 8 });
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!(f.get("type"), "A");
}

#[tokio::test]
async fn domain_nameservers_and_license_commands() {
    let mut h = harness(routes).await;
    h.app.fetch(Source::Nameservers);
    h.settle().await;
    let labels = |h: &Harness, id: i64| -> Vec<String> {
        actions::service_actions(h.app.service_view(id).unwrap()).into_iter().map(|(l, ..)| l).collect()
    };
    assert!(labels(&h, 6).iter().any(|l| l == "Change nameservers"));
    actions::trigger(&mut h.app, Action::ChangeNs(6));
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!(f.get("ns1"), "ns1.aeza.invalid");
    h.ctrl('s');
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(
        h.mock.last("POST", "/services/6/command/ns.change").unwrap().json(),
        json!({"ns": ["ns1.aeza.invalid", "ns2.aeza.invalid"]})
    );

    let isp =
        crate::api::models::Service { id: 9, name: "isp".into(), type_slug: "license".into(), ..Default::default() };
    h.app.data.services.data.as_mut().unwrap().push(isp);
    let l = labels(&h, 9);
    assert!(l.iter().any(|x| x == "Change license IP") && l.iter().any(|x| x == "New license key"), "{l:?}");
    actions::trigger(&mut h.app, Action::RegenLicenseKey(9));
    h.chars("isp");
    h.key(KeyCode::Enter);
    actions::trigger(&mut h.app, Action::ChangeLicenseIp(9));
    h.chars("300.1.1.1");
    h.ctrl('s');
    assert!(matches!(&h.app.overlay, Some(Overlay::Form(f)) if f.error.is_some()));
    h.ctrl('u');
    h.chars("10.1.1.1");
    h.ctrl('s');
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/services/9/command/regen-key"), 1);
    assert_eq!(h.mock.last("POST", "/services/9/command/change-ip").unwrap().json(), json!({"ip": "10.1.1.1"}));
}

#[tokio::test]
async fn account_name_password_and_pin() {
    let mut h = harness(routes).await;
    h.app.set_section(Section::Overview);
    h.settle().await;
    let screen = h.screen();
    assert!(screen.contains("4821") && screen.contains("Owner Name"), "{screen}");

    h.goto(Section::Settings);
    let screen = h.screen();
    assert!(screen.contains("Display name") && screen.contains("Owner Name"), "{screen}");
    super::settings::activate(&mut h.app, Setting::AccountName);
    h.ctrl('u');
    h.chars("Ops");
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.mock.last("PATCH", "/accounts/me").unwrap().json(), json!({"profile": {"name": "Ops"}}));

    super::settings::activate(&mut h.app, Setting::AccountPassword);
    h.chars("old-pass-1");
    h.key(KeyCode::Tab);
    h.ctrl('u');
    h.chars("new-pass-123");
    h.ctrl('s');
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    h.key(KeyCode::Char('y'));
    h.settle().await;
    assert_eq!(
        h.mock.last("PUT", "/accounts/me/password").unwrap().json(),
        json!({"password": "old-pass-1", "newPassword": "new-pass-123"})
    );
    let Some(Overlay::Info(info)) = &h.app.overlay else { panic!("no result") };
    assert!(info.rows.iter().any(|r| r.secret && r.value == "new-pass-123"));
}

#[tokio::test]
async fn referral_program() {
    let mut h = harness(routes).await;
    h.goto(Section::Referral);
    h.settle().await;
    let screen = h.screen();
    for needle in [
        "https://aeza.net/?ref=owner77",
        "15%",
        "20% from 10 000.00",
        "5 signed up · 2 active",
        "980.00",
        "last 30 days 120.00",
        "Pending",
        "fr*****@ex***.invalid",
        "payment",
    ] {
        assert!(screen.contains(needle), "{needle}\n{screen}");
    }
    assert!(screen.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c)));
    assert_eq!(h.app.items(), vec![Item::Referral(51)]);
}

fn pay_routes(r: &Req, hit: usize) -> (u16, String) {
    let server = || {
        let mut s = service_json(1, "web-1", "vps", "10.20.30.40");
        s["product"]["id"] = json!(100);
        s["product"]["groupId"] = json!(1);
        s
    };
    let plan = |id: i64, name: &str, order: i64, cpu: i64, price: i64| {
        json!({"id": id, "name": name, "typeSlug": "vps", "groupId": 1, "order": order,
            "parameters": {"cpu": cpu, "ram": cpu * 2, "rom": 30},
            "prices": {"base": {"hour": 100, "month": price, "year": price * 10}, "first": {"month": price - 5000}}})
    };
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/services") => list(json!([server()])),
        ("GET", "/services/1") => ok(&server()),
        ("GET", "/services/products") => list(json!([
            plan(100, "VIEs-1", 1, 1, 45000),
            plan(101, "VIEs-2", 2, 2, 90000),
            plan(102, "VIEs-9", 3, 32, 9000000)
        ])),
        ("GET", "/services/groups") => list(json!([{"id": 1, "name": "Vienna"}])),
        ("GET", "/services/orders/price") => ok(&json!({
            "totalPrice": 40000, "prolongPrice": 45000, "totalPriceWithBackups": 48000,
            "prolongPriceWithBackups": 54000, "items": [], "availability": {"status": "ok"}
        })),
        ("GET", "/services/1/change-product") if r.query.contains("102") => {
            (422, r#"{"error":"x.y","message":"incompatible"}"#.into())
        }
        ("GET", "/services/1/change-product") => ok(&json!({"price": 12300, "totalPriceAfterChange": 90000})),
        ("GET", "/services/1/resources") => ok(&json!({
            "ram": {"base": 4, "current": 2, "max": 16}, "cpu": {"base": 2, "current": 0, "max": 6}
        })),
        ("POST", "/services/1/additional-resources/get-price") => ok(&json!({
            "oneTimePayment": 5000, "priceIncrease": 10000, "totalPrice": 55000, "availability": {"status": "ok"}
        })),
        ("GET", "/services/1/networks/ipv4/price") => {
            ok(&json!({"installPrice": 9900, "price": 15000, "changePrice": 700000}))
        }
        ("GET", "/billing/payment-methods") => list(json!([
            {"slug": "yk:sbp", "name": "SBP", "group": "online", "min": 10000, "max": 5000000, "fee": 3, "order": 1},
            {"slug": "crypto:ton", "name": "TON", "group": "crypto", "min": 100, "fee": 0, "order": 2}
        ])),
        ("POST", "/billing/invoices") => ok(&json!({
            "id": 900, "status": "created", "amount": 50000, "payload": {"url": "https://pay.example.invalid/900"}
        })),
        ("GET", "/billing/invoices/900") => {
            ok(&json!({"id": 900, "status": if hit == 0 { "created" } else { "performed" }, "payload": {}}))
        }
        ("GET", "/billing/recurrent-payments/config") => (404, r#"{"message":"none"}"#.into()),
        ("GET", "/account/payment-methods") => list(json!([
            {"id": "pm-1", "status": "active", "paymentMethodSlug": "yookassa:bank_card", "details": {"displayName": "*4242"}}
        ])),
        ("GET", "/consent/me") => ok(&json!([
            {"type": "recurrent_payments", "needsDecision": true, "document": {"url": "recurrent.pdf"}}
        ])),
        ("POST", "/account/payment-methods") => {
            ok(&json!({"accountPaymentMethod": {"id": "pm-2"}, "confirmationUrl": "https://bank.example.invalid/c"}))
        }
        ("GET", "/withdraws/methods") => ok(&json!([
            {"id": 5, "name": "USDT", "min": 100000, "max": 900000, "fee": 2, "fixedFee": "1 USDT", "payload": {"type": "crypto"}},
            {"id": 6, "name": "Company", "min": 1, "payload": {"type": "legal"}}
        ])),
        ("GET", "/withdraws") => list(json!([
            {"id": 70, "amount": 150000, "status": "pending", "method": "USDT", "createdAt": "2026-12-01T00:00:00Z"}
        ])),
        ("GET", "/accounts/me") => ok(&json!({
            "email": "owner@example.invalid", "balance": 100000, "bonusBalance": 1000, "currency": "RUB",
            "withdrawBalance": 200000, "status": "active"
        })),
        _ => routes(r, hit),
    }
}

impl Harness {
    async fn pay(&mut self, a: PayAction) {
        actions::trigger(&mut self.app, Action::Pay(a));
        self.settle().await;
    }

    fn set(&mut self, key: &str, value: &str) {
        let Some(Overlay::Form(f)) = &mut self.app.overlay else { panic!("no form: {:?}", self.app.status) };
        let field = f.fields.iter_mut().find(|x| x.key == key).unwrap();
        match field.options.iter().position(|o| o.value == value) {
            Some(i) => field.idx = i,
            None if value == "on" => field.checks = vec![true],
            None => field.value = value.into(),
        }
    }

    async fn submit(&mut self) {
        self.ctrl('s');
        self.settle().await;
    }

    async fn yes(&mut self) {
        assert!(matches!(self.app.overlay, Some(Overlay::Confirm(_))), "{:?}", self.app.status);
        self.key(KeyCode::Char('y'));
        self.settle().await;
    }

    fn question(&self) -> String {
        let Some(Overlay::Confirm(c)) = &self.app.overlay else { panic!("no confirm: {:?}", self.app.status) };
        format!("{}\n{}", c.title, c.lines.join("\n"))
    }

    fn form_error(&self) -> String {
        let Some(Overlay::Form(f)) = &self.app.overlay else { panic!("no form") };
        f.error.clone().unwrap_or_default()
    }
}

#[tokio::test]
async fn orders_a_server() {
    let mut h = harness(pay_routes).await;
    h.goto(Section::Services(None));
    h.key(KeyCode::Char('n'));
    h.settle().await;
    assert!(h.screen().contains("Virtual servers"));
    h.key(KeyCode::Enter);
    let screen = h.screen();
    assert!(screen.contains("Vienna") && screen.contains("VIEs-1 · 1 vCPU"), "{screen}");
    h.key(KeyCode::Enter);
    h.settle().await;
    h.set("name", "bad name");
    h.submit().await;
    assert!(h.form_error().contains("Latin"));
    h.set("name", "web-2");
    h.set("backups", "on");
    h.submit().await;
    let q = h.question();
    for needle in
        ["Order VIEs-1?", "now: 480.00", "Renewal: 540.00", "Ubuntu 24.04", "Balance after: 530.00 ₽ (with bonuses)"]
    {
        assert!(q.contains(needle), "{needle}\n{q}");
    }
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/services/orders"), 0);
    h.yes().await;
    let body = h.mock.last("POST", "/services/orders").unwrap().json();
    assert_eq!(body["method"], "balance");
    assert_eq!(
        body["orders"],
        json!([{"productId": 100, "count": 1, "name": "web-2", "term": "month", "termCount": 1, "autoProlong": true,
            "backups": true, "parameters": {"os": "ubuntu-24.04", "sshKeyIds": [3]}, "sshKeyIds": [3]}])
    );
}

#[tokio::test]
async fn upgrades_plan_and_resources() {
    let mut h = harness(pay_routes).await;
    h.pay(PayAction::ChangePlan(1)).await;
    let screen = h.screen();
    assert!(screen.contains("VIEs-2") && screen.contains("123.00 ₽ now") && !screen.contains("VIEs-9"), "{screen}");
    h.key(KeyCode::Enter);
    h.yes().await;
    assert_eq!(
        h.mock.last("POST", "/services/1/change-product").unwrap().json(),
        json!({"method": "balance", "productId": 101})
    );

    h.pay(PayAction::AddResources(1)).await;
    h.submit().await;
    assert!(h.form_error().contains("Nothing to change"));
    h.set("ram", "5");
    h.submit().await;
    assert!(h.form_error().contains("6–20"), "{}", h.form_error());
    h.set("ram", "8");
    h.submit().await;
    let q = h.question();
    assert!(q.contains("RAM, GB: 6 → 8") && q.contains("now: 50.00") && q.contains("Renewal: 550.00"), "{q}");
    h.yes().await;
    let want = json!({"cpu": 0, "ram": 4});
    let priced = h.mock.last("POST", "/services/1/additional-resources/get-price").unwrap().json();
    assert_eq!(priced["additionalResources"], want);
    assert_eq!(
        h.mock.last("POST", "/services/1/additional-resources").unwrap().json(),
        json!({"method": "balance", "additionalResources": want})
    );
}

#[tokio::test]
async fn buys_ip_and_offers_top_up_when_short() {
    let mut h = harness(pay_routes).await;
    h.app.open_detail(DetailKind::Service(1));
    h.settle().await;
    h.pay(PayAction::BuyIp(1)).await;
    h.set("domain", "mx.example.invalid");
    h.submit().await;
    h.yes().await;
    assert_eq!(
        h.mock.last("POST", "/services/1/networks/ipv4").unwrap().json(),
        json!({"method": "balance", "domain": "mx.example.invalid"})
    );

    h.pay(PayAction::ReplaceIp { id: 1, key: "a2".into() }).await;
    let screen = h.screen();
    assert!(screen.contains("Top up 5 990.00"), "{screen}");
    h.key(KeyCode::Enter);
    h.settle().await;
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!(f.get("amount"), "5990");
    assert_eq!(h.mock.count("POST", "/services/1/networks/ipv4/a2/change"), 0);
}

#[tokio::test]
async fn top_up_shows_qr_and_waits_for_payment() {
    let mut h = harness(pay_routes).await;
    h.goto(Section::Finance);
    h.settle().await;
    h.key(KeyCode::Char('n'));
    h.settle().await;
    h.set("amount", "50");
    h.submit().await;
    assert!(h.form_error().contains("minimum is 100.00"));
    h.set("amount", "500,00");
    h.submit().await;
    assert!(h.question().contains("3% fee"));
    h.yes().await;
    assert_eq!(h.mock.last("POST", "/billing/invoices").unwrap().json(), json!({"method": "yk:sbp", "amount": 50000}));
    let screen = h.screen();
    assert!(screen.contains("https://pay.example.invalid/900") && screen.contains("▀▀"), "{screen}");
    assert!(h.screen_sized(90, 14).contains("Enlarge the window"));
    h.app.cfg.streamer_mode = true;
    let screen = h.screen();
    assert!(!screen.contains("pay.example") && !screen.contains("▀▀"), "{screen}");
    h.app.cfg.streamer_mode = false;

    for left in [1, 0] {
        h.app.invoices[0].next = std::time::Instant::now();
        h.app.on_tick();
        h.settle().await;
        assert_eq!(h.app.invoices.len(), left);
        assert_eq!(h.app.overlay.is_some(), left == 1);
    }
    assert!(h.app.status.as_ref().unwrap().0.contains("is paid"));
}

#[tokio::test]
async fn auto_top_up_with_terms() {
    let mut h = harness(pay_routes).await;
    h.goto(Section::Finance);
    h.settle().await;
    assert!(h.screen().contains("Auto top-up  off"));
    h.pay(PayAction::Autopay).await;
    let screen = h.screen();
    assert!(screen.contains("Turn auto top-up on") && screen.contains("Unlink *4242"), "{screen}");
    h.pay(PayAction::AutopaySetup).await;
    h.set("threshold", "300");
    h.set("amount", "99");
    h.submit().await;
    assert!(h.form_error().contains("minimum"));
    h.set("amount", "1000");
    h.submit().await;
    assert!(h.question().contains("https://io.aeza.net/legal/recurrent.pdf"));
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/billing/recurrent-payments/configure"), 0);
    h.yes().await;
    assert_eq!(
        h.mock.last("POST", "/consent").unwrap().json(),
        json!({"consents": [{"consentType": "recurrent_payments", "agreed": true}], "source": "lk_modal"})
    );
    assert_eq!(
        h.mock.last("POST", "/billing/recurrent-payments/configure").unwrap().json(),
        json!({"paymentMethodId": "pm-1", "balanceAmountThreshold": 30000, "paymentAmount": 100000})
    );
    h.pay(PayAction::LinkMethod(crate::api::billing::CARD)).await;
    h.key(KeyCode::Enter);
    h.settle().await;
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))));
    h.yes().await;
    assert!(h.screen().contains("https://bank.example.invalid/c"));
}

#[tokio::test]
async fn withdraws_referral_earnings() {
    let mut h = harness(pay_routes).await;
    h.goto(Section::Referral);
    h.settle().await;
    assert!(h.screen().contains("in progress"));
    h.pay(PayAction::Withdraw).await;
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!(f.field("method").unwrap().options.len(), 2);
    h.set("method", "5");
    h.set("amount", "2500");
    h.set("wallet", "");
    h.submit().await;
    assert!(h.form_error().contains("Available: 2 000.00"));
    h.set("amount", "1500");
    h.submit().await;
    assert!(h.form_error().contains("wallet"));
    h.set("wallet", "TXwallet");
    h.submit().await;
    let q = h.question();
    assert!(q.contains("To: TXwallet") && q.contains("Fee: 2% + 1 USDT"), "{q}");
    h.yes().await;
    assert_eq!(
        h.mock.last("POST", "/withdraws").unwrap().json(),
        json!({"amount": 150000, "methodId": 5, "wallet": "TXwallet"})
    );
    h.pay(PayAction::Withdraw).await;
    h.set("amount", "10");
    h.submit().await;
    h.yes().await;
    assert_eq!(h.mock.last("POST", "/withdraws").unwrap().json(), json!({"amount": 1000}));
}

fn failing_purchase(r: &Req, hit: usize) -> (u16, String) {
    if r.method == "POST" && r.path == "/services/1/networks/ipv4" {
        return (504, "gateway timeout".into());
    }
    pay_routes(r, hit)
}

#[tokio::test]
async fn failed_purchase_is_not_repeated() {
    let mut h = harness(failing_purchase).await;
    h.pay(PayAction::BuyIp(1)).await;
    h.submit().await;
    h.yes().await;
    assert_eq!(h.mock.count("POST", "/services/1/networks/ipv4"), 1);
    let (text, level, _) = h.app.status.clone().unwrap();
    assert!(level == Level::Error && text.contains("check Billing"), "{text}");
}

#[cfg(feature = "demo")]
#[tokio::test]
async fn demo_account_is_alive() {
    let (tx, rx) = unbounded_channel();
    crate::testutil::install_crypto();
    let app = App::new(Config::demo(), "default".into(), Some("demo".into()), false, tx);
    let mock = Mock::start(routes).await;
    let mut h = Harness { app, rx, mock };
    h.app.cfg.path = Some(temp_path("demo"));
    h.settle().await;
    for s in h.app.nav_sections() {
        h.goto(s.clone());
        h.settle().await;
        let _ = h.screen();
        assert!(!h.app.log.iter().any(|e| e.level == Level::Error), "{s:?}: {:?}", h.app.status);
        for item in h.app.items().into_iter().take(9) {
            let kind = match item {
                Item::Service(id) => DetailKind::Service(id),
                Item::Domain(id) => DetailKind::Domain(id),
                Item::Ticket(id) => DetailKind::Ticket(id),
                _ => continue,
            };
            h.app.open_detail(kind);
            h.settle().await;
            let _ = h.screen();
            h.app.close_detail();
        }
    }
    assert!(!h.app.log.iter().any(|e| e.level == Level::Error), "{:?}", h.app.status);

    let screen = h.screen();
    assert!(screen.contains("DEMO · not real data") && screen.contains("€") && !screen.contains("₽"), "{screen}");
    h.goto(Section::Services(None));
    let before = h.app.data.services.list().len();
    let balance = h.app.data.account.data.as_ref().unwrap().balance;
    h.pay(PayAction::Order).await;
    h.key(KeyCode::Enter);
    h.key(KeyCode::Enter);
    h.key(KeyCode::Enter);
    h.settle().await;
    h.set("name", "web-3");
    h.submit().await;
    h.settle().await;
    h.yes().await;
    h.settle().await;
    assert_eq!(h.app.data.services.list().len(), before + 1);
    assert!(h.app.data.account.data.as_ref().unwrap().balance < balance);
    assert_eq!(h.mock.requests().len(), 0);
}

fn long_rows(r: &Req, hit: usize) -> (u16, String) {
    match r.path.as_str() {
        "/services" => {
            let mut busy = service_json(3, "staging-frontend", "vps", "198.51.100.200");
            busy["currentTask"] = json!({"slug": "create", "name": "Creating the server", "status": "running"});
            let mut list_ = vec![
                service_json(1, "web-production-1", "vps", "203.0.113.100"),
                service_json(2, "database-main-01", "dedicated", "198.51.100.120"),
                busy,
                service_json(4, "long-domain-name.invalid", "domain", ""),
            ];
            for s in &mut list_ {
                s["expiresAt"] = json!("2031-05-17T12:00:00Z");
                s["price"] = json!(1_490_000);
                s["autoProlong"] = json!(true);
            }
            list(json!(list_))
        }
        "/sessions" => list(json!([
            {"id": 1, "ip": "203.0.113.100", "agent": "Firefox 146 on Linux", "createdAt": "2031-05-17T12:00:00Z"}
        ])),
        "/api-keys" => list(json!([
            {"id": 1, "name": "continuous-integration", "isActive": true, "ips": ["203.0.113.100", "203.0.113.101"],
             "lastIp": "203.0.113.100", "lastUsedAt": "2031-05-17T12:00:00Z"}
        ])),
        _ => routes(r, hit),
    }
}

#[tokio::test]
async fn narrow_tables_keep_names_and_dates() {
    let mut h = harness(long_rows).await;
    let servers = ["web-production-1", "database-main-01", "staging-frontend", "203.0.113.100"];
    for (section, needles) in [
        (Section::Services(None), &servers[..]),
        (Section::Services(Some("vps".into())), &["web-production-1", "staging-frontend"]),
        (Section::Domains(DomainKind::All), &["long-domain-name.invalid"]),
        (Section::Domains(DomainKind::Purchased), &["long-domain-name.invalid"]),
        (Section::Sessions, &["203.0.113.100"]),
        (Section::ApiKeys, &["continuous-integration"]),
    ] {
        h.goto(section.clone());
        h.settle().await;
        for w in (80..=170).step_by(5) {
            let screen = h.screen_sized(w, 40);
            for needle in needles.iter().copied().chain(["17.05.2031"]) {
                assert!(screen.contains(needle), "{section:?} {w}: {needle}\n{screen}");
            }
        }
    }
    h.goto(Section::Services(None));
    assert!(!h.screen_sized(80, 40).contains("Price"));
    let wide = h.screen_sized(190, 40);
    assert!(wide.contains("14 900.00") && wide.contains("Loc") && wide.contains(" d ↻"), "{wide}");
}

#[tokio::test]
async fn enter_never_confirms_a_charge() {
    let mut h = harness(routes).await;
    h.app.fetch(Source::Services);
    h.app.fetch(Source::Expiring);
    h.settle().await;
    actions::trigger(&mut h.app, Action::Prolong(1));
    h.settle().await;
    h.ctrl('s');
    h.settle().await;
    h.key(KeyCode::Enter);
    h.settle().await;
    assert!(matches!(h.app.overlay, Some(Overlay::Confirm(_))), "{:?}", h.app.status);
    assert_eq!(h.mock.count("POST", "/services/1/prolong"), 0);
    h.yes().await;
    assert_eq!(h.mock.count("POST", "/services/1/prolong"), 1);

    actions::trigger(&mut h.app, Action::RenewExpiring);
    h.settle().await;
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/services/prolong/bulk"), 0);
    h.key(KeyCode::Esc);

    actions::trigger(&mut h.app, Action::SetBackups { id: 1, on: true });
    h.settle().await;
    h.key(KeyCode::Enter);
    h.settle().await;
    assert_eq!(h.mock.count("POST", "/services/1/backups/enable"), 0);
    h.yes().await;
    assert_eq!(h.mock.count("POST", "/services/1/backups/enable"), 1);
}

#[tokio::test]
async fn site_follows_the_profile() {
    let mut h = harness(routes).await;
    h.goto(Section::Settings);
    assert!(h.screen().contains("aeza.net"));
    super::settings::activate(&mut h.app, Setting::Site);
    let Some(Overlay::Form(f)) = &h.app.overlay else { panic!("no form") };
    assert_eq!((f.get("profile"), f.get("site")), ("default".into(), "net".into()));
    h.key(KeyCode::Right);
    h.key(KeyCode::Tab);
    h.chars("ru-key-0123456789");
    h.ctrl('s');
    h.settle().await;
    assert!(h.screen().contains("aeza.ru"));

    h.app.cfg.set_api_key("other", "net-key-0123456789");
    h.app.switch_profile("other");
    h.settle().await;
    assert_eq!(h.app.site(), Site::Net);
    h.app.switch_profile("default");
    h.settle().await;
    assert_eq!(h.app.site(), Site::Ru);

    super::settings::activate(&mut h.app, Setting::ApiKey);
    h.app.handle(Msg::Paste("new-key-0123456789".into()));
    h.ctrl('s');
    h.settle().await;
    assert_eq!(h.app.cfg.api_key("default").as_deref(), Some("new-key-0123456789"));
    assert_eq!(h.app.site(), Site::Ru);
}

fn routes_without_prices(r: &Req, n: usize) -> (u16, String) {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/services/1/backups/price") => ok(&json!({})),
        ("GET", "/services/1/prices") => ok(&json!({"prices": {}})),
        ("GET", "/services/expiring") => {
            ok(&json!({"items": [{"id": 1, "serviceName": "web-1", "paymentTerm": "month"}], "total": 1}))
        }
        _ => routes(r, n),
    }
}

fn routes_with_price_errors(r: &Req, n: usize) -> (u16, String) {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/services/1/backups/price" | "/services/1/prices") => (400, r#"{"message": "no"}"#.into()),
        _ => routes_without_prices(r, n),
    }
}

#[tokio::test]
async fn nothing_is_charged_without_a_price() {
    for handler in [routes_without_prices, routes_with_price_errors] {
        let mut h = harness(handler).await;
        h.app.fetch(Source::Services);
        h.app.fetch(Source::Expiring);
        h.settle().await;
        for action in [Action::Prolong(1), Action::SetBackups { id: 1, on: true }, Action::RenewExpiring] {
            h.app.status = None;
            actions::trigger(&mut h.app, action);
            h.settle().await;
            assert!(h.app.overlay.is_none(), "{:?}", h.app.status);
            assert!(h.app.status.as_ref().is_some_and(|(t, ..)| t.contains("price")), "{:?}", h.app.status);
        }
        assert!(h.mock.requests().iter().all(|r| r.method == "GET"));
    }
}
