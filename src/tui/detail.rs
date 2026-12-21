use serde_json::Value;

use super::{
    actions::{Action, service_actions},
    app::{App, DetailKind, ServiceExtra},
};
use crate::{
    api::{
        de::value_to_string,
        models::{Domain, PriceBreakdown, Service, TicketState},
    },
    util::{self, ParamKind, Tone, fmt_dt, fmt_left, money, term_short},
};

pub struct Button {
    pub label: String,
    pub action: Action,
    pub danger: bool,
}

#[derive(Default)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub tone: Option<Tone>,
    pub prefix: String,
    pub copy: Option<String>,
    pub secret: bool,
    pub sensitive: bool,
    pub action: Option<Action>,
}

impl Row {
    fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: value.into(), ..Self::default() }
    }

    fn copy(label: impl Into<String>, value: impl Into<String>) -> Self {
        let value = value.into();
        Self { copy: (!value.is_empty()).then(|| value.clone()), ..Self::new(label, value) }
    }

    fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    fn secret(mut self) -> Self {
        self.secret = true;
        self.sensitive = true;
        self
    }

    pub fn shown(&self, app: &App) -> String {
        if (self.secret && !app.show_secrets && !app.revealing()) || (self.sensitive && app.hiding()) {
            util::blur(&self.value)
        } else {
            self.value.clone()
        }
    }

    fn prefix(mut self, p: impl Into<String>) -> Self {
        self.prefix = p.into();
        self
    }

    fn tone(mut self, t: Tone) -> Self {
        self.tone = Some(t);
        self
    }

    fn focusable(&self) -> bool {
        self.copy.is_some() || self.action.is_some()
    }
}

pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

pub struct TextLine {
    pub text: String,
    pub tone: Option<Tone>,
    pub bold: bool,
}

#[derive(Default)]
pub struct Model {
    pub title: String,
    pub badge: String,
    pub buttons: Vec<Button>,
    pub sections: Vec<Section>,
    pub text: Vec<TextLine>,
    pub loading: bool,
    pub collapsible: bool,
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focusable {
    Toggle,
    Button(usize),
    Row(usize, usize),
}

impl Model {
    pub fn buttons_visible(&self) -> bool {
        !self.collapsible || self.open
    }

    pub fn focusables(&self) -> Vec<Focusable> {
        let mut v = Vec::new();
        if self.collapsible && !self.buttons.is_empty() {
            v.push(Focusable::Toggle);
        }
        if self.buttons_visible() {
            v.extend((0..self.buttons.len()).map(Focusable::Button));
        }
        for (si, s) in self.sections.iter().enumerate() {
            for (ri, r) in s.rows.iter().enumerate() {
                if r.focusable() {
                    v.push(Focusable::Row(si, ri));
                }
            }
        }
        v
    }

    pub fn row(&self, f: Focusable) -> Option<&Row> {
        match f {
            Focusable::Row(s, r) => self.sections.get(s)?.rows.get(r),
            Focusable::Button(_) | Focusable::Toggle => None,
        }
    }

    pub fn activate(&self, cursor: usize) -> Option<Action> {
        let f = *self.focusables().get(cursor)?;
        match f {
            Focusable::Toggle => Some(Action::ToggleActions),
            Focusable::Button(i) => self.buttons.get(i).map(|b| b.action.clone()),
            Focusable::Row(..) => {
                let r = self.row(f)?;
                r.action
                    .clone()
                    .or_else(|| r.copy.clone().map(|v| if r.secret { Action::CopySecret(v) } else { Action::Copy(v) }))
            }
        }
    }

    pub fn copy_value(&self, cursor: usize) -> Option<(String, bool)> {
        let f = *self.focusables().get(cursor)?;
        let r = self.row(f)?;
        r.copy.clone().map(|v| (v, r.secret))
    }
}

pub fn build(app: &App, width: usize) -> Option<Model> {
    let d = app.detail.as_ref()?;
    let mut m = match d.kind {
        DetailKind::Service(id) => service(app, id),
        DetailKind::Domain(id) => domain(app, id),
        DetailKind::Ticket(id) => ticket(app, id, width),
        DetailKind::SshKey(id) => ssh_key(app, id),
        DetailKind::ApiKey(id) => api_key(app, id),
        DetailKind::Session(id) => session(app, id),
    };
    let slots: &[&str] = match d.kind {
        DetailKind::Service(_) => &["service", "services"],
        DetailKind::Domain(_) => &["domain", "domains"],
        DetailKind::Ticket(_) => &["support"],
        _ => &[],
    };
    let notice = notice_rows(app, slots, width.saturating_sub(6));
    if !notice.is_empty() {
        m.sections.insert(0, Section { title: "Aeza notice".into(), rows: notice });
    }
    m.collapsible = !app.detail_wide;
    m.open = d.actions_open;
    Some(m)
}

fn flatten(prefix: &str, v: &Value, out: &mut Vec<(String, String)>) {
    if out.len() >= 80 {
        return;
    }
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&key, x, out);
            }
        }
        Value::Array(a) if a.iter().all(|x| !x.is_object() && !x.is_array()) => {
            let joined = a.iter().map(value_to_string).collect::<Vec<_>>().join(", ");
            if !joined.is_empty() {
                out.push((prefix.to_string(), joined));
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                flatten(&format!("{prefix}[{i}]"), x, out);
            }
        }
        Value::Null => {}
        other => {
            let s = value_to_string(other);
            if !s.is_empty() {
                out.push((prefix.to_string(), s));
            }
        }
    }
}

fn service(app: &App, id: i64) -> Model {
    let extra = app.extra.get(&id);
    let Some(s) = app.service_view(id) else {
        return Model {
            title: format!("#{id}"),
            buttons: Vec::new(),
            sections: Vec::new(),
            text: Vec::new(),
            loading: extra.is_none_or(|x| x.full.loading),
            ..Model::default()
        };
    };
    let cur = app.currency();
    let buttons =
        service_actions(s).into_iter().map(|(label, action, danger)| Button { label, action, danger }).collect();

    let (status, tone) = util::service_status(&s.status);
    let mut main = vec![Row::new("Status", format!("● {status}")).tone(tone)];
    if let Some(t) = &s.current_task {
        let (ts, tt) = util::task_status(&t.status);
        let spin = if t.is_active() { format!("{} ", app.spinner()) } else { String::new() };
        main.push(Row::new("Task", format!("{spin}{} — {ts}", t.title())).tone(tt));
    }
    if let Some(a) = s.abuse_text() {
        main.push(Row::new("Abuse", a).tone(Tone::Bad));
    }
    if let Some(i) = &s.under_incident {
        main.push(Row::new("Incident", i.clone()).tone(Tone::Warn));
    }
    let kind = s.type_name();
    let plan = s.product_title();
    main.push(Row::new("Plan", if kind.is_empty() { plan } else { format!("{plan} · {kind}") }));
    if let Some(l) = s.location_code.as_deref().map(util::location).filter(|l| !l.is_empty()) {
        main.push(Row::new("Location", l));
    }
    main.push(Row::new("Price", format!("{} / {}", money(s.price, &cur), term_short(&s.payment_term))).sensitive());
    if let Some(b) = app.extra.get(&id).and_then(|x| x.price.data.as_ref()) {
        main.extend(price_rows(b, &cur));
    }
    main.push(Row::new("Auto-renewal", if s.auto_prolong { "on" } else { "off" }).tone(if s.auto_prolong {
        Tone::Good
    } else {
        Tone::Warn
    }));
    main.push(Row::new("Created", fmt_dt(&s.created_at)));
    if !s.expires_at.is_empty() {
        let tone = util::expiry_tone(&s.expires_at, Tone::Info);
        main.push(
            Row::new("Paid until", format!("{} ({})", fmt_dt(&s.expires_at), fmt_left(&s.expires_at))).tone(tone),
        );
    }
    let mut sections = vec![Section { title: "General".into(), rows: main }];

    let mut params = Vec::new();
    flatten("", &s.parameters, &mut params);
    let mut secure = Vec::new();
    flatten("", &s.secure_parameters, &mut secure);
    let mut by_kind = |kind: ParamKind| -> Vec<(String, String)> {
        let (hit, rest): (Vec<_>, Vec<_>) = params.drain(..).partition(|(k, _)| util::param_kind(k) == kind);
        params = rest;
        hit
    };
    let resources = by_kind(ParamKind::Resource);
    let network = by_kind(ParamKind::Network);
    let logins = by_kind(ParamKind::Login);
    let other = params;

    sections.push(Section { title: "Resources".into(), rows: resource_rows(s, &resources) });
    sections.push(Section { title: "Network".into(), rows: network_rows(s, extra, &network) });

    if let Some(ex) = extra {
        let mut load = Vec::new();
        let room = app.detail_width.saturating_sub(17).clamp(10, 72);
        for (stat, label, tone) in [("cpu_usage", "CPU", Tone::Info), ("memory_usage", "RAM", Tone::Good)] {
            let Some(v) = ex.stats.get(stat).filter(|v| v.len() >= 2) else { continue };
            if !load.is_empty() {
                load.push(Row::new("", ""));
            }
            let last = v.last().copied().unwrap_or_default();
            let avg = v.iter().sum::<f64>() / v.len() as f64;
            let max = v.iter().copied().fold(0.0, f64::max);
            load.push(Row::new(label, format!("now {last:.1}% · avg {avg:.1}% · max {max:.1}%")).tone(tone));
            let top = util::chart_top(v);
            let chart = util::braille_chart(v, room, 4, top);
            let n = chart.len();
            for (i, line) in chart.into_iter().enumerate() {
                let axis = match i {
                    0 => format!("{:>5} ┤", format!("{}%", util::num(top))),
                    _ if i + 1 == n => format!("{:>5} ┤", "0%"),
                    _ if i == n / 2 => format!("{:>5} ┤", format!("{}%", util::num(top / 2.0))),
                    _ => format!("{:>5} │", ""),
                };
                load.push(Row::new("", line).tone(tone).prefix(axis));
            }
            load.push(Row::new("", "─".repeat(room)).tone(Tone::Dim).prefix(format!("{:>5} └", "")));
            let ends = format!("{:<w$}now", "−60 min", w = room.saturating_sub(3));
            load.push(Row::new("", ends).tone(Tone::Dim).prefix(format!("{:>5}  ", "")));
        }
        if !load.is_empty() {
            sections.push(Section { title: "Load, last hour".into(), rows: load });
        }

        if ex.backups.loading || ex.backups.data.is_some() || ex.backups.error.is_some() {
            let mut rows: Vec<Row> = ex
                .backups
                .list()
                .iter()
                .map(|b| {
                    let (st, tone) = util::backup_status(&b.status);
                    let size = b.size.map(util::backup_size).unwrap_or_default();
                    let mut r = Row::new(
                        b.name.clone(),
                        format!(
                            "{} · {st}{}",
                            fmt_dt(&b.created_at),
                            if size.is_empty() { String::new() } else { format!(" · {size}") }
                        ),
                    )
                    .tone(tone);
                    r.action = Some(Action::BackupMenu { id, backup: b.id, name: b.name.clone() });
                    r
                })
                .collect();
            if rows.is_empty() {
                let text = if ex.backups.loading {
                    format!("{} loading…", app.spinner())
                } else if let Some(err) = &ex.backups.error {
                    if err.contains("HTTP 400") {
                        "backups are not enabled for this service".into()
                    } else {
                        err.clone()
                    }
                } else {
                    "no backups".into()
                };
                rows.push(Row::new("", text).tone(Tone::Dim));
            }
            let mut head = Vec::new();
            if let Some(on) = s.backups {
                let (v, tone) = if on { ("on", Tone::Good) } else { ("off", Tone::Dim) };
                head.push(Row::new("Automatic", v).tone(tone));
            }
            if let Some(sch) = util::backup_schedule(&s.schedule) {
                head.push(Row::new("Schedule", util::schedule_label(&sch)));
            }
            head.append(&mut rows);
            sections.push(Section { title: "Backups".into(), rows: head });
        }
    }

    let mut creds: Vec<Row> =
        logins.into_iter().map(|(k, v)| Row::copy(util::param_label(&k), v).sensitive()).collect();
    for (k, v) in secure {
        let r = Row::copy(util::param_label(&k), v);
        creds.push(if util::param_kind(&k) == ParamKind::Login { r.sensitive() } else { r.secret() });
    }
    if !creds.is_empty() {
        let title = if creds.iter().any(|r| r.secret) { "Credentials (s — reveal)" } else { "Credentials" };
        sections.push(Section { title: title.into(), rows: creds });
    }
    if !other.is_empty() {
        let rows = other.into_iter().map(|(k, v)| Row::copy(k, v)).collect();
        sections.push(Section { title: "Other".into(), rows });
    }
    sections.retain(|sec| !sec.rows.is_empty());

    Model {
        title: s.title(),
        badge: format!("#{}", s.id),
        buttons,
        sections,
        text: Vec::new(),
        loading: extra.is_some_and(|x| x.full.loading),
        ..Model::default()
    }
}

fn resource_rows(s: &Service, params: &[(String, String)]) -> Vec<Row> {
    let leaf = |k: &str| k.rsplit('.').next().unwrap_or(k).to_string();
    let find = |key: &str| -> Option<String> {
        params.iter().find(|(k, _)| k == key || k.ends_with(&format!(".{key}"))).map(|(_, v)| v.clone())
    };
    let fallback: Vec<(&str, String)> = s.resources();
    let get = |key: &str| find(key).or_else(|| fallback.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()));
    let mut rows = Vec::new();
    if let Some(v) = get("cpu") {
        rows.push(Row::new("CPU", util::param_value("cpu", &v)));
    }
    if let Some(v) = get("ram") {
        rows.push(Row::new("RAM", util::param_value("ram", &v)));
    }
    if let Some(v) = get("rom") {
        let kind = find("rom.type").or_else(|| find("type")).map(|t| format!(" {}", t.to_uppercase()));
        rows.push(Row::new("Disk", format!("{}{}", util::param_value("rom", &v), kind.unwrap_or_default())));
    }
    if let Some(v) = find("os") {
        rows.push(Row::copy("OS", v.clone()));
        if let Some(r) = rows.last_mut() {
            r.value = util::pretty_os(&v);
        }
    }
    for (k, v) in params {
        if !matches!(leaf(k).as_str(), "cpu" | "ram" | "rom" | "type" | "os") {
            rows.push(Row::copy(util::param_label(k), util::param_value(k, v)));
        }
    }
    rows
}

fn network_rows(s: &Service, extra: Option<&ServiceExtra>, params: &[(String, String)]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let ips = extra.and_then(|x| x.ipv4.data.as_ref()).filter(|v| !v.is_empty());
    match ips {
        Some(ips) => {
            for ip in ips {
                let label = if ip.value == s.ip && ips.len() > 1 { "IPv4 (main)" } else { "IPv4" };
                let mut r = Row::copy(label, ip.value.clone()).sensitive();
                if !ip.gateway.is_empty() {
                    r.value = format!("{}  gw {}  {}", ip.value, ip.gateway, ip.mask);
                }
                if !ip.key.is_empty() {
                    r.action = Some(Action::IpMenu { id: s.id, key: ip.key.clone() });
                }
                seen.push(ip.value.clone());
                rows.push(r);
                if !ip.domain.is_empty() {
                    rows.push(Row::copy("PTR", ip.domain.clone()).sensitive());
                }
            }
        }
        None if !s.ip.is_empty() => {
            seen.push(s.ip.clone());
            rows.push(Row::copy("IPv4", s.ip.clone()).sensitive());
        }
        None => {}
    }
    match extra.and_then(|x| x.ipv6.data.as_ref()).filter(|v| !v.is_empty()) {
        Some(nets) => {
            for n in nets {
                let net = if n.prefix.is_empty() { n.value.clone() } else { format!("{}/{}", n.value, n.prefix) };
                seen.push(n.value.clone());
                let mut r = Row::copy("IPv6", net.clone()).sensitive();
                if !n.gateway.is_empty() {
                    r.value = format!("{net}  gw {}", n.gateway);
                }
                rows.push(r);
                for ip in n.ips.iter().filter(|ip| **ip != n.value) {
                    seen.push(ip.clone());
                    rows.push(Row::copy("", ip.clone()).sensitive());
                }
            }
        }
        None => {
            for v6 in s.ipv6_list() {
                seen.push(v6.split('/').next().unwrap_or_default().to_string());
                rows.push(Row::copy("IPv6", v6).sensitive());
            }
        }
    }
    let net = params
        .iter()
        .find(|(k, _)| k == "net" || k.ends_with(".net"))
        .map(|(_, v)| v.clone())
        .or_else(|| s.resources().into_iter().find(|(k, _)| *k == "net").map(|(_, v)| v));
    if let Some(v) = net {
        rows.push(Row::new("Channel", util::param_value("net", &v)));
    }
    for (k, v) in params {
        let leaf = k.rsplit('.').next().unwrap_or(k);
        if leaf == "net" || v.split(", ").all(|x| seen.iter().any(|s| s == x.split('/').next().unwrap_or(x))) {
            continue;
        }
        rows.push(Row::copy(util::param_label(k), v.clone()).sensitive());
    }
    rows
}

fn domain(app: &App, id: i64) -> Model {
    let d = app.data.domains.list().iter().find(|d| d.id == id);
    let slot = app.records.get(&id);
    let mut info = Vec::new();
    if let Some(d) = d {
        let (st, tone) = util::domain_status(&d.status);
        info.push(Row::copy("Domain", d.name.clone()).sensitive());
        info.push(Row::new("Status", format!("● {st}")).tone(tone));
        if let Some(r) = &d.status_reason {
            info.push(Row::new("Reason", r.clone()).tone(Tone::Warn));
        }
        if let Some(t) = &d.verification_token
            && d.status == "pending_verification"
        {
            info.push(Row::copy("TXT name", format!("_verify.{}", d.name)));
            info.push(Row::copy("TXT value", t.clone()));
        }
        if !d.observed_nameservers.is_empty() {
            info.push(Row::copy("Current NS", d.observed_nameservers.join(", ")));
        }
        let ns = app.data.nameservers.list();
        if !ns.is_empty() {
            info.push(Row::copy("Aeza NS", ns.join(", ")));
        }
        info.push(Row::new("Added", fmt_dt(&d.created_at)));
    }
    let mut rows: Vec<Row> = slot
        .map(|s| s.list())
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let mut extra = vec![format!("TTL {}", r.ttl)];
            if let Some(p) = r.priority {
                extra.push(format!("prio {p}"));
            }
            if let (Some(w), Some(p)) = (r.weight, r.port) {
                extra.push(format!("w {w} port {p}"));
            }
            if !r.is_enabled {
                extra.push("disabled".into());
            }
            let mut row =
                Row::new(format!("{:<5} {}", r.kind, r.name), format!("{}  ({})", r.content, extra.join(", ")))
                    .sensitive();
            if !r.is_enabled {
                row.tone = Some(Tone::Dim);
            }
            row.action = Some(Action::RecordMenu { domain: id, record: r.id });
            row
        })
        .collect();
    let loading = slot.is_some_and(|s| s.loading);
    if rows.is_empty() {
        let text = if loading {
            format!("{} loading…", app.spinner())
        } else if let Some(err) = slot.and_then(|s| s.error.clone()) {
            err
        } else {
            "no records".into()
        };
        rows.push(Row::new("", text).tone(Tone::Dim));
    }
    let count = slot.map_or(0, |s| s.list().len());
    Model {
        title: d.map_or_else(|| format!("#{id}"), |d| app.mask(&d.name)),
        badge: format!("#{id}"),
        buttons: domain_buttons(d, id),
        sections: vec![
            Section { title: "Domain".into(), rows: info },
            Section { title: format!("DNS records ({count}) — Enter: actions"), rows },
        ],
        text: Vec::new(),
        loading,
        ..Model::default()
    }
}

fn domain_buttons(d: Option<&Domain>, id: i64) -> Vec<Button> {
    let status = d.map_or("", |d| d.status.as_str());
    let mut v = Vec::new();
    if status == "pending_verification" {
        v.push(Button { label: "Verify ownership".into(), action: Action::VerifyDomain(id), danger: false });
    }
    if matches!(status, "pending_delegation" | "degraded") {
        v.push(Button { label: "Check delegation".into(), action: Action::CheckDelegation(id), danger: false });
    }
    v.push(Button { label: "Add record".into(), action: Action::AddRecord(id), danger: false });
    v.push(Button { label: "Refresh".into(), action: Action::Refresh, danger: false });
    v.push(Button { label: "Delete domain".into(), action: Action::DeleteDomain(id), danger: true });
    v
}

fn ticket(app: &App, id: i64, width: usize) -> Model {
    let t = app.find_ticket(id);
    let slot = app.messages.get(&id);
    let mut info = Vec::new();
    let mut buttons = vec![Button { label: "Reply".into(), action: Action::TicketReply(id), danger: false }];
    if let Some((t, state)) = t {
        info.push(Row::new("Subject", t.name.clone()));
        let (st, tone) = ticket_state(state);
        info.push(Row::new("Status", format!("● {st}")).tone(tone));
        if t.is_abuse {
            info.push(Row::new("Abuse", "yes").tone(Tone::Bad));
        }
        if let Some(sid) = t.service_id {
            let name = app.find_service(sid).map(Service::title).unwrap_or_default();
            let mut r = Row::new("Service", format!("{name} #{sid}"));
            r.action = Some(Action::OpenService(sid));
            info.push(r);
        }
        if state == TicketState::Open {
            buttons.push(Button { label: "Mark solved".into(), action: Action::TicketSolve(id), danger: false });
        } else {
            buttons.push(Button { label: "Rate support".into(), action: Action::RateTicket(id), danger: false });
        }
    }
    let last_support = slot.and_then(|s| s.list().iter().rev().find(|m| m.role == "support" && m.id > 0));
    if let Some(m) = last_support {
        for (reaction, on, off) in
            [("like", "Like last reply", "Remove like"), ("dislike", "Dislike last reply", "Remove dislike")]
        {
            let (label, set) = if m.reaction == reaction { (off, "none") } else { (on, reaction) };
            let action = Action::React { ticket: id, message: m.id, reaction: set };
            buttons.push(Button { label: label.into(), action, danger: false });
        }
    }
    buttons.push(Button { label: "Refresh".into(), action: Action::Refresh, danger: false });

    let mut text = Vec::new();
    match slot {
        Some(s) if s.data.is_some() => {
            for m in s.list() {
                let who = m
                    .author
                    .as_ref()
                    .map(|a| a.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| if m.role == "support" { "Support".into() } else { "You".into() });
                let tone = if m.role == "support" { Tone::Info } else { Tone::Good };
                let mark = match m.reaction.as_str() {
                    "like" => " · you liked it",
                    "dislike" => " · you disliked it",
                    _ => "",
                };
                text.push(TextLine {
                    text: format!("{who} · {}{mark}", fmt_dt(&m.created_at)),
                    tone: Some(tone),
                    bold: true,
                });
                for l in util::wrap(&util::strip_html(&m.body), width.saturating_sub(2)) {
                    text.push(TextLine { text: format!("  {l}"), tone: None, bold: false });
                }
                for file in &m.files {
                    text.push(TextLine {
                        text: format!("  ⎘ {}  {}", file.name, file.url),
                        tone: Some(Tone::Dim),
                        bold: false,
                    });
                }
                text.push(TextLine { text: String::new(), tone: None, bold: false });
            }
            if text.is_empty() {
                text.push(TextLine { text: "no messages".into(), tone: Some(Tone::Dim), bold: false });
            }
        }
        Some(s) if s.error.is_some() => {
            text.push(TextLine { text: s.error.clone().unwrap_or_default(), tone: Some(Tone::Bad), bold: false });
        }
        _ => text.push(TextLine {
            text: format!("{} loading messages…", app.spinner()),
            tone: Some(Tone::Dim),
            bold: false,
        }),
    }
    Model {
        title: t.map_or_else(|| format!("#{id}"), |(t, _)| t.name.clone()),
        badge: format!("#{id}"),
        buttons,
        sections: vec![Section { title: "Ticket".into(), rows: info }],
        text,
        loading: slot.is_some_and(|s| s.loading),
        ..Model::default()
    }
}

pub fn ticket_state(s: TicketState) -> (&'static str, Tone) {
    match s {
        TicketState::Open => ("open", Tone::Info),
        TicketState::Solved => ("solved", Tone::Good),
        TicketState::Closed => ("closed", Tone::Dim),
    }
}

fn price_rows(b: &PriceBreakdown, cur: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    if b.items.len() > 1 || b.discount > 0.0 {
        let n = b.items.len();
        for (i, item) in b.items.iter().enumerate() {
            let branch = if i + 1 == n && b.discount <= 0.0 { "└" } else { "├" };
            let count = item.count.filter(|c| (*c - 1.0).abs() > f64::EPSILON).map(|c| format!(" × {}", util::num(c)));
            let text =
                format!("{}{} {}", util::price_item(&item.slug), count.unwrap_or_default(), money(item.price, cur));
            rows.push(Row::new("", text).tone(Tone::Dim).prefix(format!("{:>5} {branch}", "")).sensitive());
        }
        if b.discount > 0.0 {
            let text = format!("discount −{}", money(b.discount, cur));
            rows.push(Row::new("", text).tone(Tone::Good).prefix(format!("{:>5} └", "")).sensitive());
        }
    }
    if b.prolong_price > 0.0 && (b.prolong_price - b.total_price).abs() > 0.005 {
        rows.push(Row::new("Renewal price", money(b.prolong_price, cur)).sensitive());
    }
    rows
}

fn notice_rows(app: &App, slots: &[&str], width: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for a in app.notices(slots) {
        if !a.title.trim().is_empty() {
            rows.push(Row::new("", util::strip_html(&a.title)).tone(Tone::Warn));
        }
        for line in util::wrap(&util::strip_html(&a.body), width) {
            rows.push(Row::new("", line));
        }
    }
    rows
}

fn ssh_key(app: &App, id: i64) -> Model {
    let k = app.data.ssh_keys.list().iter().find(|k| k.id == id);
    let mut rows = Vec::new();
    if let Some(k) = k {
        rows.push(Row::copy("Name", k.name.clone()));
        rows.push(Row::copy("Public key", k.public_key.clone()).sensitive());
        rows.push(Row::new("Added to new servers", if k.auto_assign { "yes" } else { "no" }));
        rows.push(Row::new("Added", fmt_dt(&k.created_at)));
    }
    Model {
        title: k.map_or_else(|| format!("#{id}"), |k| k.name.clone()),
        badge: format!("#{id}"),
        buttons: vec![
            Button { label: "Edit".into(), action: Action::EditSshKey(id), danger: false },
            Button { label: "Delete key".into(), action: Action::DeleteSshKey(id), danger: true },
        ],
        sections: vec![Section { title: "SSH key".into(), rows }],
        ..Model::default()
    }
}

fn api_key(app: &App, id: i64) -> Model {
    let k = app.data.api_keys.list().iter().find(|k| k.id == id);
    let mut rows = Vec::new();
    let mut buttons = Vec::new();
    if let Some(k) = k {
        let ips = if k.ips.is_empty() { "any".into() } else { k.ips.join(", ") };
        rows.push(Row::copy("Name", k.name.clone()));
        let (st, tone) = if k.is_active { ("active", Tone::Good) } else { ("disabled", Tone::Dim) };
        rows.push(Row::new("Status", st).tone(tone));
        rows.push(Row::copy("Allowed IPs", ips).sensitive());
        rows.push(Row::new("Last used", k.last_used_at.as_deref().map(fmt_dt).unwrap_or_else(|| "never".into())));
        if let Some(ip) = &k.last_ip {
            rows.push(Row::copy("Last IP", ip.clone()).sensitive());
        }
        rows.push(Row::new("Created", fmt_dt(&k.created_at)));
        buttons.push(Button { label: "Edit".into(), action: Action::EditApiKeyItem(id), danger: false });
        let (label, danger) = if k.is_active { ("Disable", true) } else { ("Enable", false) };
        buttons.push(Button { label: label.into(), action: Action::ApiKeyActive { id, on: !k.is_active }, danger });
        buttons.push(Button { label: "Delete key".into(), action: Action::DeleteApiKey(id), danger: true });
    }
    Model {
        title: k.map_or_else(|| format!("#{id}"), |k| k.name.clone()),
        badge: format!("#{id}"),
        buttons,
        sections: vec![Section { title: "API key".into(), rows }],
        ..Model::default()
    }
}

fn session(app: &App, id: i64) -> Model {
    let s = app.data.sessions.list().iter().find(|s| s.id == id);
    let mut rows = Vec::new();
    let mut buttons = Vec::new();
    if let Some(s) = s {
        rows.push(Row::copy("IP", s.ip.clone()).sensitive());
        rows.push(Row::copy("Agent", s.agent.clone()));
        rows.push(Row::new("Started", fmt_dt(&s.created_at)));
        if s.is_current {
            rows.push(Row::new("Current", "yes").tone(Tone::Good));
        } else {
            buttons.push(Button { label: "Close session".into(), action: Action::CloseSession(id), danger: true });
        }
    }
    buttons.push(Button { label: "Close all other sessions".into(), action: Action::CloseOtherSessions, danger: true });
    Model {
        title: s.map_or_else(|| format!("#{id}"), |s| util::trunc(&s.agent, 40)),
        badge: format!("#{id}"),
        buttons,
        sections: vec![Section { title: "Session".into(), rows }],
        ..Model::default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn flatten_nested() {
        let mut out = Vec::new();
        flatten(
            "",
            &json!({"os": {"name": "Ubuntu"}, "ips": ["1.1.1.1", "2.2.2.2"], "x": null, "disks": [{"size": 10}]}),
            &mut out,
        );
        assert!(out.contains(&("os.name".into(), "Ubuntu".into())));
        assert!(out.contains(&("ips".into(), "1.1.1.1, 2.2.2.2".into())));
        assert!(out.contains(&("disks[0].size".into(), "10".into())));
        assert_eq!(out.len(), 3);
    }
}
