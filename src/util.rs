use chrono::{DateTime, Local};
use serde_json::Value;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn parse_dt(s: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Local))
}

pub fn fmt_dt(s: &str) -> String {
    parse_dt(s).map_or_else(|| s.to_string(), |d| d.format("%d.%m.%Y %H:%M").to_string())
}

pub fn fmt_date(s: &str) -> String {
    parse_dt(s).map_or_else(|| s.to_string(), |d| d.format("%d.%m.%Y").to_string())
}

fn days_between(s: &str, now: DateTime<Local>) -> Option<i64> {
    Some((parse_dt(s)? - now).num_hours().div_euclid(24))
}

pub fn days_left(s: &str) -> Option<i64> {
    days_between(s, Local::now())
}

fn left_text(days: Option<i64>) -> String {
    match days {
        None => String::new(),
        Some(0) => "today".to_string(),
        Some(d) if d > 0 => format!("in {d} d"),
        Some(d) => format!("overdue {} d", -d),
    }
}

pub fn fmt_left(s: &str) -> String {
    left_text(days_left(s))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Info,
    Dim,
}

pub fn expiry_tone(s: &str, default: Tone) -> Tone {
    match days_left(s) {
        Some(d) if d < 0 => Tone::Bad,
        Some(d) if d <= 3 => Tone::Warn,
        _ => default,
    }
}

pub fn ago(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s ago"),
        60..3600 => format!("{}m ago", secs / 60),
        _ => format!("{}h ago", secs / 3600),
    }
}

pub fn currency_symbol(code: &str) -> String {
    match code.to_ascii_uppercase().as_str() {
        "RUB" | "RUR" => "₽".into(),
        "USD" => "$".into(),
        "EUR" => "€".into(),
        other => other.to_string(),
    }
}

pub fn money(v: f64, currency: &str) -> String {
    let s = format!("{:.2}", v.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, "00"));
    let mut grouped = String::with_capacity(int.len() + int.len() / 3);
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(ch);
    }
    let sign = if v < 0.0 { "-" } else { "" };
    let sym = currency_symbol(currency);
    if sym.is_empty() { format!("{sign}{grouped}.{frac}") } else { format!("{sign}{grouped}.{frac} {sym}") }
}

pub fn parse_minor(s: &str) -> Option<i64> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let digits = |x: &str| x.chars().all(|c| c.is_ascii_digit());
    if int.is_empty() || int.len() > 12 || frac.len() > 2 || !digits(int) || !digits(frac) {
        return None;
    }
    let frac: i64 = format!("{frac:0<2}").parse().ok()?;
    int.parse::<i64>().ok().map(|v| v * 100 + frac)
}

pub fn qr_lines(text: &str) -> Vec<String> {
    const QUIET: usize = 2;
    let Ok(code) = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L) else { return Vec::new() };
    let n = code.width();
    let cells = code.to_colors();
    let dark = |x: usize, y: usize| {
        let inside = (QUIET..QUIET + n).contains(&x) && (QUIET..QUIET + n).contains(&y);
        inside && cells[(y - QUIET) * n + x - QUIET] == qrcode::Color::Dark
    };
    let side = n + 2 * QUIET;
    (0..side)
        .step_by(2)
        .map(|y| {
            (0..side)
                .map(|x| match (dark(x, y), dark(x, y + 1)) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                })
                .collect()
        })
        .collect()
}

pub fn term_label(term: &str) -> &'static str {
    match term {
        "hour" => "hour",
        "half_day" => "12 hours",
        "day" => "day",
        "week" => "week",
        "month" => "month",
        "quarter_year" => "3 months",
        "half_year" => "6 months",
        "year" => "year",
        "eternal" => "forever",
        _ => "—",
    }
}

pub fn per_month(price: f64, term: &str) -> f64 {
    let factor = match term {
        "hour" => 24.0 * 30.0,
        "half_day" => 60.0,
        "day" => 30.0,
        "week" => 30.0 / 7.0,
        "quarter_year" => 1.0 / 3.0,
        "half_year" => 1.0 / 6.0,
        "year" => 1.0 / 12.0,
        "eternal" => 0.0,
        _ => 1.0,
    };
    price * factor
}

pub fn term_short(term: &str) -> &'static str {
    match term {
        "hour" => "h",
        "half_day" => "12h",
        "day" => "day",
        "week" => "wk",
        "month" => "mo",
        "quarter_year" => "qtr",
        "half_year" => "6mo",
        "year" => "yr",
        "eternal" => "∞",
        _ => "",
    }
}

pub fn service_status(status: &str) -> (&'static str, Tone) {
    match status {
        "active" => ("active", Tone::Good),
        "activation_wait" => ("activating", Tone::Info),
        "suspended" => ("suspended", Tone::Warn),
        "prolong_wait" => ("awaiting renewal", Tone::Warn),
        "rescue" => ("rescue mode", Tone::Warn),
        "blocked" => ("blocked", Tone::Bad),
        "deleted" => ("deleted", Tone::Dim),
        _ => ("?", Tone::Dim),
    }
}

pub fn task_status(status: &str) -> (&'static str, Tone) {
    match status {
        "queued" => ("queued", Tone::Info),
        "running" | "wait_child" => ("running", Tone::Info),
        "success" => ("done", Tone::Good),
        "failed" => ("failed", Tone::Bad),
        "cancelled" => ("cancelled", Tone::Dim),
        "manual" => ("manual", Tone::Warn),
        _ => ("?", Tone::Dim),
    }
}

pub fn domain_status(status: &str) -> (&'static str, Tone) {
    match status {
        "active" => ("active", Tone::Good),
        "pending_verification" => ("pending verification", Tone::Warn),
        "pending_delegation" => ("pending delegation", Tone::Warn),
        "degraded" => ("degraded", Tone::Bad),
        "archived" => ("archived", Tone::Dim),
        "deleted" => ("deleted", Tone::Dim),
        _ => ("?", Tone::Dim),
    }
}

pub fn backup_status(status: &str) -> (&'static str, Tone) {
    match status {
        "active" => ("ready", Tone::Good),
        "creating" => ("creating", Tone::Info),
        "deleted" => ("deleted", Tone::Dim),
        _ => ("?", Tone::Dim),
    }
}

pub fn transaction_status(status: &str) -> (&'static str, Tone) {
    match status {
        "performed" => ("performed", Tone::Dim),
        "created" => ("created", Tone::Warn),
        "cancelled" => ("cancelled", Tone::Bad),
        _ => ("—", Tone::Dim),
    }
}

pub fn transaction_type(kind: &str) -> &'static str {
    match kind {
        "manual" => "manual",
        "replenishment" => "top-up",
        "prolong" => "renewal",
        "buy" | "order" => "purchase",
        "change_product" => "plan change",
        "edit_resources" => "resources",
        "tips" => "tips",
        "paid_task" => "paid task",
        "buy_gift" => "gift",
        "compensation" => "compensation",
        "refund" => "refund",
        "overdraft_comission" => "fee",
        _ => "—",
    }
}

pub fn bytes(v: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = v;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < UNITS.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{v:.0} {}", UNITS[i]) } else { format!("{v:.1} {}", UNITS[i]) }
}

pub fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub const SCHEDULE_KINDS: [(&str, &str); 3] = [("daily", "day"), ("weekly", "week"), ("monthly", "month")];
pub const WEEK_DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    pub kind: String,
    pub limit: u32,
    pub week_day: u32,
    pub month_day: u32,
}

pub fn backup_schedule(v: &Value) -> Option<Schedule> {
    let kind = v.get("type").and_then(Value::as_str).filter(|s| !s.is_empty())?.to_string();
    let n = |k: &str| v.get(k).and_then(crate::api::de::value_to_f64).map_or(0, |x| x as u32);
    Some(Schedule { kind, limit: n("limit"), week_day: n("weekDay"), month_day: n("monthDay") })
}

pub fn schedule_label(s: &Schedule) -> String {
    let when = match s.kind.as_str() {
        "daily" => "every day".to_string(),
        "weekly" => {
            format!("every {}", WEEK_DAYS.get(s.week_day.saturating_sub(1) as usize).copied().unwrap_or("week"))
        }
        "monthly" => format!("monthly, day {}", s.month_day.max(1)),
        other => other.to_string(),
    };
    if s.limit > 0 { format!("{when} · keep {}", s.limit) } else { when }
}

pub fn mime(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" | "log" | "conf" | "cfg" | "ini" => "text/plain",
        "json" => "application/json",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        _ => "application/octet-stream",
    }
}

pub const MAX_UPLOAD: u64 = 20 * 1024 * 1024;

pub fn attachment_paths(text: &str) -> Result<Vec<std::path::PathBuf>, String> {
    let mut out = Vec::new();
    for raw in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let path = match raw.strip_prefix("~/") {
            Some(rest) => dirs::home_dir().map(|h| h.join(rest)).ok_or("no home directory")?,
            None => std::path::PathBuf::from(raw),
        };
        let meta = std::fs::metadata(&path).map_err(|e| format!("{raw}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{raw}: not a file"));
        }
        if meta.len() > MAX_UPLOAD {
            return Err(format!("{raw}: larger than 20 MB"));
        }
        out.push(path);
    }
    Ok(out)
}

pub fn duration_short(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ if s % 3600 / 60 == 0 => format!("{} h", s / 3600),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

pub fn withdraw_status(status: &str) -> (&str, Tone) {
    match status {
        "success" => ("done", Tone::Good),
        "pending" => ("in progress", Tone::Warn),
        "docs_review" => ("documents under review", Tone::Warn),
        "cancelled" => ("cancelled", Tone::Bad),
        other => (other, Tone::Dim),
    }
}

pub fn referral_action(action: &str) -> &str {
    match action {
        "registration" => "sign-up",
        "invoice" => "invoice",
        "payment" => "payment",
        other => other,
    }
}

pub fn bonus_title(slug: &str) -> String {
    match slug {
        "discount" => "Discount".into(),
        "bonus_balance" => "Bonus balance".into(),
        "service" => "Free service".into(),
        other => {
            let s = other.replace(['_', '-'], " ");
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

pub fn bonus_text(b: &crate::api::models::Bonus, currency: &str) -> String {
    let f = |k: &str| b.payload.get(k).and_then(crate::api::de::value_to_f64).filter(|v| *v > 0.0);
    let pct = |v: f64| format!("−{}%", num((v * 100.0).round()));
    match b.type_slug.as_str() {
        "discount" => match (f("value"), f("order"), f("prolong")) {
            (Some(v), ..) => format!("{} on everything", pct(v)),
            (None, Some(o), Some(r)) if (o - r).abs() < f64::EPSILON => format!("{} on everything", pct(o)),
            (None, Some(o), Some(r)) => format!("{} on orders, {} on renewals", pct(o), pct(r)),
            (None, Some(o), None) => format!("{} on orders", pct(o)),
            (None, None, Some(r)) => format!("{} on renewals", pct(r)),
            _ => "discount".into(),
        },
        "bonus_balance" => format!("+{} to bonus balance", money(f("amount").unwrap_or(0.0) / 100.0, currency)),
        "service" => match (f("serviceId"), f("productId")) {
            (Some(s), _) => format!("for service #{}", num(s)),
            (_, Some(p)) => format!("product #{}", num(p)),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

pub fn bonus_validity(b: &crate::api::models::Bonus) -> String {
    if b.type_slug == "bonus_balance" {
        return String::new();
    }
    if let Some(at) = b.expires_at.as_deref().filter(|s| !s.is_empty()) {
        return format!("until {}", fmt_date(at));
    }
    match b.duration {
        None => "no time limit".into(),
        Some(s) if s >= 86_400.0 => format!("lasts {} d", num((s / 86_400.0).round())),
        Some(s) => format!("lasts {} h", num((s / 3600.0).round().max(1.0))),
    }
}

pub fn bonus_state(b: &crate::api::models::Bonus) -> (&'static str, Tone) {
    if b.is_expired {
        ("expired", Tone::Dim)
    } else if b.is_activated {
        ("active", Tone::Good)
    } else {
        ("Enter — activate", Tone::Warn)
    }
}

pub fn price_item(slug: &str) -> String {
    match slug {
        "base" => "plan".into(),
        "ip" | "ipv4" => "IPv4".into(),
        "ipv6" => "IPv6".into(),
        "backups" | "backup" => "backups".into(),
        "cpu" => "vCPU".into(),
        "ram" => "RAM".into(),
        "rom" | "disk" => "disk".into(),
        other => other.replace(['_', '-'], " "),
    }
}

pub fn backup_size(v: f64) -> String {
    if v >= 1_048_576.0 { bytes(v) } else { gigabytes(v) }
}

fn gigabytes(v: f64) -> String {
    let tb = "TB";
    if v >= 1024.0 && v % 1024.0 == 0.0 {
        format!("{} {tb}", num(v / 1024.0))
    } else if v >= 1000.0 && v % 1000.0 == 0.0 {
        format!("{} {tb}", num(v / 1000.0))
    } else {
        format!("{} GB", num(v))
    }
}

fn megabits(v: f64) -> String {
    if v >= 1000.0 { format!("{} Gbit/s", num(v / 1000.0)) } else { format!("{} Mbit/s", num(v)) }
}

pub fn pretty_os(value: &str) -> String {
    let mut parts = value.split(['_', '-']).filter(|p| !p.is_empty());
    let Some(name) = parts.next() else { return value.to_string() };
    let lower = name.to_lowercase();
    let pretty = match lower.as_str() {
        "ubuntu" => "Ubuntu".to_string(),
        "debian" => "Debian".into(),
        "centos" => "CentOS".into(),
        "almalinux" | "alma" => "AlmaLinux".into(),
        "rocky" | "rockylinux" => "Rocky Linux".into(),
        "fedora" => "Fedora".into(),
        "alpine" => "Alpine".into(),
        "arch" | "archlinux" => "Arch Linux".into(),
        "freebsd" => "FreeBSD".into(),
        "opensuse" => "openSUSE".into(),
        "oracle" | "oraclelinux" => "Oracle Linux".into(),
        "windows" => "Windows".into(),
        "proxmox" => "Proxmox".into(),
        _ => {
            let mut c = name.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    };
    let rest: Vec<String> = parts
        .map(|p| {
            let ubuntu_version = lower == "ubuntu" && p.len() == 4 && p.chars().all(|c| c.is_ascii_digit());
            if ubuntu_version { format!("{}.{}", &p[..2], &p[2..]) } else { p.to_string() }
        })
        .collect();
    if rest.is_empty() { pretty } else { format!("{pretty} {}", rest.join(" ")) }
}

fn param_leaf(key: &str) -> &str {
    if key == "rom.type" || key.ends_with(".rom.type") { "rom.type" } else { key.rsplit('.').next().unwrap_or(key) }
}

pub fn param_label(key: &str) -> String {
    match param_leaf(key) {
        "cpu" => "CPU".into(),
        "ram" => "RAM".into(),
        "rom" => "Disk".into(),
        "rom.type" => "Disk type".into(),
        "net" => "Network".into(),
        "os" => "OS".into(),
        "username" | "user" | "login" => "Username".into(),
        "password" | "pass" => "Password".into(),
        _ => key.to_string(),
    }
}

pub fn param_value(key: &str, value: &str) -> String {
    let leaf = param_leaf(key);
    if leaf == "rom.type" {
        return value.to_uppercase();
    }
    if leaf == "os" {
        return pretty_os(value);
    }
    let Ok(v) = value.trim().parse::<f64>() else { return value.to_string() };
    match leaf {
        "cpu" => format!("{} vCPU", num(v)),
        "ram" | "rom" => gigabytes(v),
        "net" => megabits(v),
        _ => value.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Resource,
    Network,
    Login,
    Other,
}

pub fn param_kind(key: &str) -> ParamKind {
    let leaf = param_leaf(key);
    let base = leaf.split('[').next().unwrap_or(leaf);
    match base {
        "cpu" | "ram" | "rom" | "rom.type" | "os" | "disk" | "gpu" => ParamKind::Resource,
        "username" | "user" | "login" => ParamKind::Login,
        "net" | "ip" | "ips" | "ipv4" | "ipv6" | "hostname" | "host" | "domain" | "mac" | "gateway" | "mask"
        | "netmask" | "ptr" | "dns" | "bandwidth" => ParamKind::Network,
        _ => ParamKind::Other,
    }
}

pub fn type_label(slug: &str, name: &str) -> String {
    let cyrillic = name.chars().any(|c| ('\u{400}'..='\u{4FF}').contains(&c));
    if !name.trim().is_empty() && !cyrillic {
        return name.trim().to_string();
    }
    let known = match slug.to_lowercase().as_str() {
        "vps" => "VPS",
        "dedicated" | "dedic" | "dedicated_server" => "Dedicated",
        "storage" | "storage_vps" => "Storage",
        "hicpu" | "hi_cpu" | "hi-cpu" => "Hi-CPU",
        "vpn" => "VPN",
        "domain" | "domains" => "Domains",
        "ssl" => "SSL",
        "gpu" => "GPU",
        "colocation" | "colo" => "Colocation",
        "s3" => "S3",
        "license" | "licenses" => "Licenses",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    slug.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            if w.len() <= 3 {
                w.to_uppercase()
            } else {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

pub const SERVICE_CATEGORIES: [(&str, &str); 5] = [
    ("vps", "Virtual servers"),
    ("dedicated", "Dedicated servers"),
    ("enterprise", "Enterprise servers"),
    ("storage", "Storage VPS"),
    ("license", "ISPmanager licenses"),
];

pub const DOMAIN: &str = "domain";
pub const OTHER: &str = "other";

pub fn service_category(text: &str) -> &'static str {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["domain", "домен"]) {
        DOMAIN
    } else if has(&["storage", "хранил"]) {
        "storage"
    } else if has(&["enterprise", "энтерпрайз", "корпоратив"]) {
        "enterprise"
    } else if has(&["dedic", "выделен"]) {
        "dedicated"
    } else if has(&["licen", "лиценз", "ispmanager"]) {
        "license"
    } else if has(&["vps", "vds", "virtual", "виртуал", "hicpu", "hi-cpu", "hi_cpu"]) {
        "vps"
    } else {
        OTHER
    }
}

pub fn category_rank(key: &str) -> usize {
    SERVICE_CATEGORIES.iter().position(|(k, _)| *k == key).unwrap_or(SERVICE_CATEGORIES.len())
}

pub fn category_label(key: &str) -> &'static str {
    SERVICE_CATEGORIES.iter().find(|(k, _)| *k == key).map_or("Other", |(_, l)| l)
}

pub fn location(code: &str) -> String {
    let c = code.trim().to_lowercase();
    let (country, city) = match c.as_str() {
        "at" => ("Austria", "Vienna"),
        "de" => ("Germany", "Frankfurt am Main"),
        "nl" => ("Netherlands", "Amsterdam"),
        "se" => ("Sweden", "Stockholm"),
        "fi" => ("Finland", "Helsinki"),
        "ru" => ("Russia", "Moscow"),
        "us" => ("United States", ""),
        "gb" | "uk" => ("United Kingdom", ""),
        "fr" => ("France", ""),
        "pl" => ("Poland", ""),
        "kz" => ("Kazakhstan", ""),
        "tr" => ("Turkey", ""),
        "hk" => ("Hong Kong", ""),
        "" => return String::new(),
        _ => return c.to_uppercase(),
    };
    let up = c.to_uppercase();
    if city.is_empty() { format!("{country} ({up})") } else { format!("{country}, {city} ({up})") }
}

pub fn braille_chart(values: &[f64], width: usize, rows: usize, top: f64) -> Vec<String> {
    const BITS: [[u8; 4]; 2] = [[0x40, 0x04, 0x02, 0x01], [0x80, 0x20, 0x10, 0x08]];
    let (width, rows) = (width.max(1), rows.max(1));
    let cols = width * 2;
    let levels = rows * 4;
    let top = top.max(f64::EPSILON);
    let sample = |c: usize| -> f64 {
        match values.len() {
            0 => 0.0,
            1 => values[0],
            n => {
                let x = c as f64 * (n - 1) as f64 / (cols - 1).max(1) as f64;
                let (i, frac) = (x.floor() as usize, x.fract());
                let next = values[(i + 1).min(n - 1)];
                values[i] + (next - values[i]) * frac
            }
        }
    };
    let level = |v: f64| ((v / top).clamp(0.0, 1.0) * (levels - 1) as f64).round() as usize;
    let mut grid = vec![vec![0u8; width]; rows];
    let mut prev = None;
    for c in 0..cols {
        let y = level(sample(c));
        let (lo, hi) = prev.map_or((y, y), |p: usize| (p.min(y), p.max(y)));
        for dot in lo..=hi {
            let row = rows - 1 - dot / 4;
            grid[row][c / 2] |= BITS[c % 2][dot % 4];
        }
        prev = Some(y);
    }
    grid.into_iter()
        .map(|r| r.into_iter().map(|b| char::from_u32(0x2800 + u32::from(b)).unwrap_or(' ')).collect())
        .collect()
}

pub fn chart_top(values: &[f64]) -> f64 {
    let max = values.iter().copied().fold(0.0, f64::max);
    [5.0, 10.0, 25.0, 50.0, 100.0].into_iter().find(|t| max <= *t).unwrap_or(max)
}

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

pub fn trunc(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

pub fn pad(s: &str, w: usize) -> String {
    let cur = width(s);
    if cur >= w { s.to_string() } else { format!("{s}{}", " ".repeat(w - cur)) }
}

pub fn blur(s: &str) -> String {
    if s.is_empty() { String::new() } else { "•".repeat(s.chars().count().clamp(4, 10)) }
}

pub fn fit(s: &str, w: usize) -> String {
    pad(&trunc(s, w), w)
}

pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let max = max.max(8);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut lw = 0;
        for word in para.split(' ') {
            let ww = width(word);
            if lw > 0 && lw + 1 + ww > max {
                out.push(std::mem::take(&mut line));
                lw = 0;
            }
            if ww > max {
                for ch in word.chars() {
                    let cw = ch.width().unwrap_or(0);
                    if lw + cw > max {
                        out.push(std::mem::take(&mut line));
                        lw = 0;
                    }
                    line.push(ch);
                    lw += cw;
                }
                continue;
            }
            if lw > 0 {
                line.push(' ');
                lw += 1;
            }
            line.push_str(word);
            lw += ww;
        }
        out.push(line);
    }
    out
}

pub fn strip_html(s: &str) -> String {
    let s = s
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n")
        .replace("</li>", "\n");
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;

    fn iso(d: DateTime<Local>) -> String {
        d.to_rfc3339()
    }

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(6261.5, "RUB"), "6 261.50 ₽");
        assert_eq!(money(1_234_567.0, "usd"), "1 234 567.00 $");
        assert_eq!(money(-12.0, ""), "-12.00");
        assert_eq!(money(999.999, "EUR"), "1 000.00 €");
        assert_eq!(money(5.0, "KZT"), "5.00 KZT");
    }

    #[test]
    fn dates() {
        assert_eq!(fmt_dt("garbage"), "garbage");
        assert_eq!(fmt_date("garbage"), "garbage");
        let d = "2026-01-02T03:04:05Z";
        assert_eq!(fmt_date(d).len(), 10);
        assert_eq!(fmt_dt(d).len(), 16);
        let now = Local::now();
        assert_eq!(days_between(&iso(now + TimeDelta::hours(30)), now), Some(1));
        assert_eq!(days_between(&iso(now + TimeDelta::hours(2)), now), Some(0));
        assert_eq!(days_between(&iso(now - TimeDelta::hours(2)), now), Some(-1));
        assert_eq!(days_between("x", now), None);
    }

    #[test]
    fn relative_and_tones() {
        assert_eq!(left_text(None), "");
        assert_eq!(left_text(Some(0)), "today");
        assert_eq!(left_text(Some(5)), "in 5 d");
        assert_eq!(left_text(Some(-3)), "overdue 3 d");
        assert_eq!(ago(5), "5s ago");
        assert_eq!(ago(125), "2m ago");
        assert_eq!(ago(7300), "2h ago");
        let now = Local::now();
        assert_eq!(fmt_left(&iso(now + TimeDelta::days(10))), "in 9 d");
        let now = Local::now();
        assert_eq!(expiry_tone(&iso(now - TimeDelta::days(2)), Tone::Dim), Tone::Bad);
        assert_eq!(expiry_tone(&iso(now + TimeDelta::days(2)), Tone::Dim), Tone::Warn);
        assert_eq!(expiry_tone(&iso(now + TimeDelta::days(20)), Tone::Info), Tone::Info);
        assert_eq!(expiry_tone("", Tone::Dim), Tone::Dim);
    }

    #[test]
    fn labels_cover_all_variants() {
        for t in crate::api::parse::TERMS {
            assert_ne!(term_label(t), "—", "{t}");
            assert!(!term_short(t).is_empty(), "{t}");
        }
        assert_eq!(term_label("x"), "—");
        assert_eq!(term_short("x"), "");
        for s in ["active", "activation_wait", "suspended", "prolong_wait", "rescue", "blocked", "deleted"] {
            assert_ne!(service_status(s).0, "?", "{s}");
        }
        for s in ["queued", "running", "wait_child", "success", "failed", "cancelled", "manual"] {
            assert_ne!(task_status(s).0, "?", "{s}");
        }
        for s in ["active", "pending_verification", "pending_delegation", "degraded", "archived", "deleted"] {
            assert_ne!(domain_status(s).0, "?", "{s}");
        }
        for s in ["active", "creating", "deleted"] {
            assert_ne!(backup_status(s).0, "?", "{s}");
        }
        for s in ["performed", "created", "cancelled"] {
            assert_ne!(transaction_status(s).0, "—", "{s}");
        }
        for k in [
            "manual",
            "replenishment",
            "prolong",
            "buy",
            "order",
            "change_product",
            "edit_resources",
            "tips",
            "paid_task",
            "buy_gift",
            "compensation",
            "refund",
            "overdraft_comission",
        ] {
            assert_ne!(transaction_type(k), "—", "{k}");
        }
        assert_eq!(service_status("x"), ("?", Tone::Dim));
        assert_eq!(task_status("x").0, "?");
        assert_eq!(domain_status("x").0, "?");
        assert_eq!(backup_status("x").0, "?");
        assert_eq!(transaction_status("x").0, "—");
        assert_eq!(transaction_type("x"), "—");
    }

    #[test]
    fn parameters_have_units() {
        assert_eq!(param_value("cpu", "2"), "2 vCPU");
        assert_eq!(param_value("ram", "4"), "4 GB");
        assert_eq!(param_value("config.ram", "0.5"), "0.5 GB");
        assert_eq!(param_value("rom", "60"), "60 GB");
        assert_eq!(param_value("rom", "4096"), "4 TB");
        assert_eq!(param_value("rom", "2000"), "2 TB");
        assert_eq!(param_value("rom", "1920"), "1920 GB");
        assert_eq!(param_value("net", "300"), "300 Mbit/s");
        assert_eq!(param_value("net", "1000"), "1 Gbit/s");
        assert_eq!(param_value("net", "2500"), "2.5 Gbit/s");
        assert_eq!(param_value("rom.type", "nvme"), "NVME");
        assert_eq!(param_value("os", "ubuntu"), "Ubuntu");
        assert_eq!(param_value("ram", "lots"), "lots");
        assert_eq!(param_value("ports", "5"), "5");
        assert_eq!(param_label("cpu"), "CPU");
        assert_eq!(param_label("x.ram"), "RAM");
        assert_eq!(param_label("rom"), "Disk");
        assert_eq!(param_label("a.rom.type"), "Disk type");
        assert_eq!(param_label("net"), "Network");
        assert_eq!(param_label("os"), "OS");
        assert_eq!(param_label("username"), "Username");
        assert_eq!(param_label("password"), "Password");
        assert_eq!(param_label("custom"), "custom");
        assert_eq!(param_value("os", "ubuntu_2604"), "Ubuntu 26.04");
        assert_eq!(pretty_os("debian_12"), "Debian 12");
        assert_eq!(pretty_os("windows-2022-std"), "Windows 2022 std");
        assert_eq!(pretty_os("rockylinux_9"), "Rocky Linux 9");
        assert_eq!(pretty_os("almalinux"), "AlmaLinux");
        assert_eq!(pretty_os("nixos_24"), "Nixos 24");
        assert_eq!(pretty_os("ubuntu_lts"), "Ubuntu lts");
        assert_eq!(pretty_os(""), "");
    }

    #[test]
    fn text_helpers() {
        assert_eq!(trunc("hello world", 6), "hello…");
        assert_eq!(trunc("hi", 6), "hi");
        assert_eq!(trunc("hello", 0), "");
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(pad("abcd", 2), "abcd");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(blur(""), "");
        assert_eq!(blur("1.2"), "••••");
        assert_eq!(blur("192.168.100.200"), "••••••••••");
        assert_eq!(width("ab"), 2);
        assert_eq!(wrap("aaa bbb ccc", 8), vec!["aaa bbb", "ccc"]);
        assert_eq!(wrap("0123456789abcdef", 8), vec!["01234567", "89abcdef"]);
        assert_eq!(wrap("a\nb", 10), vec!["a", "b"]);
        assert_eq!(wrap("x 0123456789", 8), vec!["x", "01234567", "89"]);
        assert_eq!(strip_html("<p>Hi&nbsp;<b>there</b></p><br>ok &amp; done"), "Hi there\n\nok & done");
        assert_eq!(strip_html("a &lt;b&gt; &quot;c&quot; &#39;d&#39;"), "a <b> \"c\" 'd'");
        let chart = braille_chart(&[0.0, 100.0], 2, 2, 100.0);
        assert_eq!(chart.len(), 2);
        assert!(chart.iter().all(|l| l.chars().count() == 2));
        assert_eq!(chart, vec!["\u{2800}\u{287C}".to_string(), "\u{28F0}\u{2803}".to_string()]);
        assert_eq!(braille_chart(&[], 3, 1, 10.0), vec!["⣀⣀⣀".to_string()]);
        assert_eq!(braille_chart(&[5.0], 1, 1, 0.0).len(), 1);
        assert_eq!(chart_top(&[3.0, 7.0]), 10.0);
        assert_eq!(chart_top(&[0.5]), 5.0);
        assert_eq!(chart_top(&[150.0]), 150.0);
        assert_eq!(type_label("vps", "Виртуальные серверы"), "VPS");
        assert_eq!(type_label("dedicated", ""), "Dedicated");
        assert_eq!(type_label("hi_cpu", "Hi-CPU VPS"), "Hi-CPU VPS");
        assert_eq!(type_label("game_server", "Игровые"), "Game Server");
        assert_eq!(type_label("ip_pool", ""), "IP Pool");
        assert_eq!(service_category("domain Домены"), DOMAIN);
        assert_eq!(service_category("hicpu Hi-CPU"), "vps");
        assert_eq!(service_category("vps Виртуальные серверы"), "vps");
        assert_eq!(service_category("storage_vps Storage VPS"), "storage");
        assert_eq!(service_category("enterprise_vps"), "enterprise");
        assert_eq!(service_category("dedicated"), "dedicated");
        assert_eq!(service_category("isp Лицензия ISPmanager"), "license");
        assert_eq!(service_category("vpn"), OTHER);
        assert_eq!(category_label("storage"), "Storage VPS");
        assert_eq!(category_label("x"), "Other");
        assert_eq!(category_rank("vps"), 0);
        assert_eq!(per_month(120.0, "year"), 10.0);
        assert_eq!(per_month(10.0, "day"), 300.0);
        assert_eq!(per_month(10.0, "month"), 10.0);
        assert_eq!(per_month(10.0, "eternal"), 0.0);
        assert_eq!(category_rank(OTHER), 5);
        assert_eq!(location("at"), "Austria, Vienna (AT)");
        assert_eq!(location("US"), "United States (US)");
        assert_eq!(location("xx"), "XX");
        assert_eq!(location(" "), "");
        assert_eq!(param_kind("os"), ParamKind::Resource);
        assert_eq!(param_kind("rom.type"), ParamKind::Resource);
        assert_eq!(param_kind("net"), ParamKind::Network);
        assert_eq!(param_kind("ipv4[0]"), ParamKind::Network);
        assert_eq!(param_kind("description"), ParamKind::Other);
        assert_eq!(param_kind("ssh.username"), ParamKind::Login);
        assert_eq!(bytes(512.0), "512 B");
        assert_eq!(bytes(1536.0), "1.5 KB");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(2.25), "2.25");
    }

    #[test]
    fn amounts_and_qr() {
        for (text, want) in
            [("500", Some(50000)), ("499,9", Some(49990)), ("1 234.05", Some(123_405)), ("0.01", Some(1))]
        {
            assert_eq!(parse_minor(text), want, "{text}");
        }
        for bad in ["", "-5", "1.234", "abc", ".5", "1.2.3", "1e5"] {
            assert_eq!(parse_minor(bad), None, "{bad}");
        }
        let qr = qr_lines("https://pay.example.invalid/900");
        let w = qr[0].chars().count();
        assert!(w > 20 && qr.iter().all(|l| l.chars().count() == w) && qr.len() == w.div_ceil(2));
    }
}
