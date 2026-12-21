use std::time::{Duration, Instant};

use chrono::{SecondsFormat, TimeDelta, Utc};
use serde_json::{Value, json};

pub const BASE_URL: &str = "demo:";
const TASK: Duration = Duration::from_secs(8);
const CAPS: [&str; 11] = [
    "ctl",
    "ctl.force_off",
    "remote.vnc",
    "rescue",
    "change_password",
    "backups",
    "reinstall",
    "ip",
    "charts",
    "rename",
    "manual_delete",
];
const GROUPS: [(i64, &str, &str, &str); 4] = [
    (1, "Vienna", "at", "VIEs"),
    (2, "Amsterdam", "nl", "NLs"),
    (3, "Helsinki", "fi", "HELs"),
    (4, "Frankfurt", "de", "FRAs"),
];
const SIZES: [(i64, i64, i64, i64); 5] =
    [(1, 2, 30, 499), (2, 4, 60, 899), (4, 8, 120, 1699), (6, 16, 240, 3199), (12, 32, 480, 6299)];
const TERMS: [(&str, f64); 6] =
    [("hour", 0.002), ("week", 0.27), ("month", 1.0), ("quarter_year", 2.85), ("half_year", 5.46), ("year", 10.56)];

type Reply = Result<Value, (u16, &'static str)>;

enum Event {
    TaskDone { service: i64, set: Value },
    BackupReady { service: i64, backup: i64 },
    Paid(i64),
    SupportReply(i64),
}

pub struct Demo {
    next_id: i64,
    account: Value,
    services: Vec<Value>,
    backups: Vec<(i64, Value)>,
    ips: Vec<(i64, Value)>,
    domains: Vec<Value>,
    records: Vec<(i64, Value)>,
    tickets: Vec<Value>,
    messages: Vec<(i64, Value)>,
    transactions: Vec<Value>,
    keys: Vec<Value>,
    api_keys: Vec<Value>,
    sessions: Vec<Value>,
    notifications: Vec<Value>,
    bonuses: Vec<Value>,
    invoices: Vec<Value>,
    methods: Vec<Value>,
    withdrawals: Vec<Value>,
    autopay: Option<Value>,
    accepted_terms: bool,
    events: Vec<(Instant, Event)>,
}

fn at(offset: TimeDelta) -> String {
    (Utc::now() + offset).to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn ago(days: i64, hours: i64) -> String {
    at(-(TimeDelta::days(days) + TimeDelta::hours(hours)))
}

fn list(items: impl IntoIterator<Item = Value>) -> Value {
    let items: Vec<Value> = items.into_iter().collect();
    json!({ "total": items.len(), "items": items })
}

fn id_of(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or(0)
}

fn merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                merge(t.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (t, p) => *t = p.clone(),
    }
}

fn of(rows: &[(i64, Value)], owner: i64) -> Value {
    list(rows.iter().filter(|(o, _)| *o == owner).map(|(_, v)| v.clone()))
}

fn plan(id: i64) -> Option<Value> {
    let (group, size) = (id / 100, usize::try_from(id % 100 - 1).ok()?);
    let (_, _, _, prefix) = GROUPS.iter().find(|g| g.0 == group)?;
    let (cpu, ram, rom, price) = *SIZES.get(size)?;
    let base: serde_json::Map<String, Value> =
        TERMS.iter().map(|(t, k)| ((*t).to_string(), json!((price as f64 * k).round() as i64))).collect();
    Some(json!({
        "id": id, "name": format!("{prefix}-{}", size + 1), "typeSlug": "vps", "typeName": "VPS", "groupId": group,
        "order": size, "parameters": {"cpu": cpu, "ram": ram, "rom": rom, "net": 1000}, "prices": {"base": base}
    }))
}

fn plans() -> Vec<Value> {
    GROUPS.iter().flat_map(|g| (1..=SIZES.len() as i64).filter_map(move |n| plan(g.0 * 100 + n))).collect()
}

fn server(id: i64, name: &str, plan_id: i64, os: &str, ip: &str, days: i64) -> Value {
    let p = plan(plan_id).unwrap_or_default();
    let code = GROUPS.iter().find(|g| g.0 == plan_id / 100).map_or("at", |g| g.2);
    json!({
        "id": id, "name": name, "ip": ip, "status": "active", "typeSlug": "vps", "locationCode": code,
        "price": p["prices"]["base"]["month"], "paymentTerm": "month", "autoProlong": true,
        "createdAt": ago(210 + id % 7 * 13, 5), "expiresAt": at(TimeDelta::days(days) + TimeDelta::hours(6)),
        "product": p, "capabilities": CAPS, "backups": true,
        "schedule": {"type": "weekly", "limit": 3, "weekDay": 7},
        "ipv6": [{"value": format!("2001:db8:{id:x}::1"), "prefix": 64}],
        "parameters": {"os": os, "cpu": p["parameters"]["cpu"], "ram": p["parameters"]["ram"],
            "rom": p["parameters"]["rom"], "net": 1000, "username": "root", "hostname": format!("{name}.host.invalid")},
        "secureParameters": {"password": "vK7#mQ2pXw9Lr4Tz"}
    })
}

fn address(ip: &str, domain: &str) -> Value {
    let gateway = ip.rsplit_once('.').map(|(net, _)| format!("{net}.1")).unwrap_or_default();
    json!({"key": ip.replace('.', ""), "value": ip, "gateway": gateway, "mask": "255.255.255.0", "domain": domain})
}

impl Demo {
    pub fn new() -> Self {
        let mut mail = server(1007, "mail", 301, "debian_12", "92.0.418.25", 2);
        mail["autoProlong"] = json!(false);
        let mut stage = server(1004, "staging", 202, "ubuntu_2404", "198.376.100.44", 5);
        stage["backups"] = json!(false);
        stage["schedule"] = Value::Null;
        let mut db = server(1003, "db-main", 404, "debian_12", "345.12.678.77", 41);
        merge(&mut db, &json!({"typeSlug": "hicpu", "product": {"typeName": "Hi-CPU", "typeSlug": "hicpu"}}));
        let mut store = server(1005, "backup-store", 105, "debian_12", "345.12.678.120", 64);
        merge(
            &mut store,
            &json!({"typeSlug": "storage", "price": 799, "parameters": {"cpu": 2, "ram": 4, "rom": 4000},
                "product": {"name": "STOR-4", "typeName": "Storage", "typeSlug": "storage"}}),
        );
        let mut game = server(1006, "render-node", 405, "ubuntu_2404", "345.12.678.200", 88);
        merge(
            &mut game,
            &json!({"typeSlug": "dedicated", "price": 14_900, "backups": false, "schedule": null,
                "parameters": {"cpu": 32, "ram": 128, "rom": 3840, "net": 10000},
                "product": {"name": "Ryzen 9 9950X", "typeName": "Dedicated", "typeSlug": "dedicated"}}),
        );
        let domain = json!({
            "id": 1008, "name": "host.invalid", "status": "active", "typeSlug": "domain", "price": 1199,
            "paymentTerm": "year", "autoProlong": true, "createdAt": ago(290, 0), "expiresAt": at(TimeDelta::days(75)),
            "product": {"name": ".com", "typeName": "Domains"}, "capabilities": ["rename"],
            "parameters": {"ns": ["ns1.host.invalid", "ns2.host.invalid"]}
        });
        let services = vec![
            server(1001, "web-prod-1", 103, "ubuntu_2404", "345.12.678.10", 23),
            server(1002, "web-prod-2", 203, "ubuntu_2404", "198.376.100.12", 23),
            db,
            stage,
            store,
            game,
            mail,
            domain,
        ];
        let mut ips: Vec<(i64, Value)> = services
            .iter()
            .filter(|s| s["ip"].is_string())
            .map(|s| {
                let name = s["name"].as_str().unwrap_or_default();
                (id_of(s), address(s["ip"].as_str().unwrap_or_default(), &format!("{name}.host.invalid")))
            })
            .collect();
        ips.push((1001, address("345.12.678.11", "cdn.host.invalid")));
        let backup = |id: i64, days: i64, gb: f64| {
            json!({"id": id, "name": format!("weekly-{}", ago(days, 0)[..10].to_string()), "status": "active",
                "size": gb * 1_073_741_824.0, "createdAt": ago(days, 3)})
        };
        let backups = [1001, 1002, 1003, 1005, 1007]
            .iter()
            .flat_map(|s| [(*s, backup(s * 10 + 1, 2, 11.4)), (*s, backup(s * 10 + 2, 9, 11.1))])
            .collect();
        let record = |id: i64, kind: &str, name: &str, content: &str, priority: Option<i64>| {
            json!({"id": id, "type": kind, "name": name, "content": content, "ttl": 3600, "priority": priority,
                "isEnabled": true})
        };
        let records = vec![
            (21, record(301, "A", "@", "345.12.678.10", None)),
            (21, record(302, "A", "www", "345.12.678.10", None)),
            (21, record(303, "AAAA", "@", "2001:db8:3e9::1", None)),
            (21, record(304, "MX", "@", "mail.host.invalid", Some(10))),
            (21, record(305, "TXT", "@", "v=spf1 mx -all", None)),
            (21, record(306, "CNAME", "cdn", "web-prod-1.host.invalid", None)),
            (22, record(307, "A", "@", "198.376.100.44", None)),
        ];
        let tx = |id: i64, kind: &str, amount: i64, service: Option<i64>, days: i64| {
            json!({"id": id, "type": kind, "amount": amount, "status": "performed", "serviceId": service,
                "createdAt": ago(days, 2), "performedAt": ago(days, 2)})
        };
        let transactions = vec![
            tx(5009, "replenishment", 10_000, None, 1),
            tx(5008, "prolong", -1699, Some(1001), 7),
            tx(5007, "prolong", -1699, Some(1002), 7),
            tx(5006, "change_product", -413, Some(1003), 12),
            tx(5005, "prolong", -14_900, Some(1006), 18),
            tx(5004, "replenishment", 20_000, None, 19),
            tx(5003, "order", -799, Some(1005), 26),
            tx(5002, "refund", 124, Some(1004), 33),
            tx(5001, "replenishment", 5000, None, 40),
        ];
        let message = |id: i64, role: &str, name: &str, body: &str, hours: i64| {
            json!({"id": id, "role": role, "author": {"name": name}, "body": body, "reaction": "none", "files": [],
                "createdAt": ago(0, hours)})
        };
        Self {
            next_id: 9000,
            account: json!({
                "id": 204_815, "email": "john@host.invalid", "status": "active", "currency": "EUR",
                "balance": 24_850, "bonusBalance": 500, "withdrawBalance": 3420, "tfaEnabled": true,
                "tfa": "totp", "profile": {"name": "John Doe"}, "payload": {"supportPIN": "4821"}
            }),
            services,
            backups,
            ips,
            domains: vec![
                json!({"id": 21, "name": "host.invalid", "status": "active", "createdAt": ago(290, 0),
                    "observedNameservers": ["ns1.host.invalid", "ns2.host.invalid"]}),
                json!({"id": 22, "name": "demo.invalid", "status": "active", "createdAt": ago(120, 0),
                    "observedNameservers": ["ns1.host.invalid", "ns2.host.invalid"]}),
            ],
            records,
            tickets: vec![
                json!({"id": 731, "name": "Second IPv4 is not reachable", "unreadCount": 1, "serviceId": 1001, "state": "open"}),
                json!({"id": 702, "name": "Invoice for November", "unreadCount": 0, "state": "solved"}),
            ],
            messages: vec![
                (731, message(801, "user", "John Doe", "<p>Hi! 345.12.678.11 does not answer to ping.</p>", 5)),
                (
                    731,
                    message(
                        802,
                        "support",
                        "Alice",
                        "<p>Hello! The address was missing on the interface, it is fixed. Please check.</p>",
                        4,
                    ),
                ),
                (702, message(803, "support", "Bob", "<p>The invoice is attached.</p>", 700)),
            ],
            transactions,
            keys: vec![
                json!({"id": 41, "name": "john@laptop", "autoAssign": true, "createdAt": ago(200, 0),
                    "publicKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDemoDemoDemoDemoDemoDemoDemoDemoDemoDemo john@laptop"}),
                json!({"id": 42, "name": "deploy", "autoAssign": false, "createdAt": ago(90, 0),
                    "publicKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFakeFakeFakeFakeFakeFakeFakeFakeFakeFake deploy"}),
            ],
            api_keys: vec![
                json!({"id": 51, "name": "azc", "isActive": true, "ips": [], "lastIp": "92.0.418.10", "lastUsedAt": ago(0, 0), "createdAt": ago(60, 0)}),
                json!({"id": 52, "name": "ci", "isActive": true, "ips": ["198.376.100.0/24"], "lastIp": "198.376.100.12", "lastUsedAt": ago(1, 4), "createdAt": ago(30, 0)}),
            ],
            sessions: vec![
                json!({"id": 61, "ip": "92.0.418.10", "agent": "Firefox 146 · Linux", "isCurrent": true, "createdAt": ago(3, 0)}),
                json!({"id": 62, "ip": "92.0.418.84", "agent": "Safari · iPhone", "isCurrent": false, "createdAt": ago(11, 0)}),
            ],
            notifications: vec![
                json!({"id": 71, "text": "Service mail expires in 2 days", "isRead": false, "createdAt": ago(0, 3)}),
                json!({"id": 72, "text": "Support replied to ticket #731", "isRead": false, "createdAt": ago(0, 4)}),
                json!({"id": 73, "text": "Balance topped up by 100 €", "isRead": true, "createdAt": ago(1, 2)}),
            ],
            bonuses: vec![
                json!({"id": 81, "typeSlug": "discount", "payload": {"order": 0.15, "prolong": 0.05}, "duration": 1_209_600, "isActivated": false, "isExpired": false}),
                json!({"id": 82, "typeSlug": "bonus_balance", "payload": {"amount": 500}, "isActivated": true, "isExpired": false}),
            ],
            invoices: Vec::new(),
            methods: vec![
                json!({"id": "pm-1", "status": "active", "paymentMethodSlug": "yookassa:bank_card", "details": {"displayName": "Visa *4242"}}),
            ],
            withdrawals: vec![
                json!({"id": 91, "amount": 2500, "status": "success", "method": "USDT", "createdAt": ago(34, 0)}),
            ],
            autopay: None,
            accepted_terms: false,
            events: Vec::new(),
        }
    }

    fn id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn after(&mut self, d: Duration, e: Event) {
        self.events.push((Instant::now() + d, e));
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let (due, rest): (Vec<_>, Vec<_>) = self.events.drain(..).partition(|(t, _)| *t <= now);
        self.events = rest;
        for (_, e) in due {
            match e {
                Event::TaskDone { service, set } => {
                    if let Some(s) = self.service(service) {
                        s["currentTask"] = Value::Null;
                        merge(s, &set);
                    }
                }
                Event::BackupReady { service, backup } => {
                    if let Some((_, b)) = self.backups.iter_mut().find(|(s, b)| *s == service && id_of(b) == backup) {
                        merge(b, &json!({"status": "active", "size": 11.6 * 1_073_741_824.0}));
                    }
                }
                Event::Paid(id) => {
                    let Some(i) = self.invoices.iter_mut().find(|i| id_of(i) == id) else { continue };
                    i["status"] = json!("performed");
                    let amount = i["amount"].as_i64().unwrap_or(0);
                    self.pay("replenishment", amount, None);
                }
                Event::SupportReply(ticket) => {
                    let id = self.id();
                    let body = "<p>Hello! Got it, an engineer is already looking into this.</p>";
                    self.messages.push((
                        ticket,
                        json!({"id": id, "role": "support", "author": {"name": "Alice"}, "body": body,
                            "reaction": "none", "files": [], "createdAt": at(TimeDelta::zero())}),
                    ));
                    if let Some(t) = self.tickets.iter_mut().find(|t| id_of(t) == ticket) {
                        t["unreadCount"] = json!(1);
                    }
                }
            }
        }
    }

    fn service(&mut self, id: i64) -> Option<&mut Value> {
        self.services.iter_mut().find(|s| id_of(s) == id)
    }

    fn pay(&mut self, kind: &str, amount: i64, service: Option<i64>) {
        let id = self.id();
        self.account["balance"] = json!(self.account["balance"].as_i64().unwrap_or(0) + amount);
        let now = at(TimeDelta::zero());
        self.transactions.insert(
            0,
            json!({"id": id, "type": kind, "amount": amount, "status": "performed", "serviceId": service,
                "createdAt": now, "performedAt": now}),
        );
    }

    fn buy(&mut self, kind: &str, price: i64, service: Option<i64>) -> Reply {
        if self.account["balance"].as_i64().unwrap_or(0) < price {
            return Err((400, "Not enough money on the balance"));
        }
        self.pay(kind, -price, service);
        Ok(json!({"invoice": null, "transactions": [{"status": "performed", "serviceId": service}]}))
    }

    fn task(&mut self, id: i64, name: &str, set: Value) -> Reply {
        let s = self.service(id).ok_or((404, "Service not found"))?;
        s["currentTask"] = json!({"slug": "task", "name": name, "status": "running"});
        self.after(TASK, Event::TaskDone { service: id, set });
        Ok(json!({}))
    }

    fn prolong(&mut self, id: i64, term: &str, count: i64) -> Reply {
        let price = self.term_price(id, term) * count;
        let done = self.buy("prolong", price, Some(id))?;
        let days = match term {
            "week" => 7,
            "quarter_year" => 91,
            "half_year" => 182,
            "year" => 365,
            _ => 30,
        };
        if let Some(s) = self.service(id) {
            let until = s["expiresAt"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
            if let Some(t) = until {
                s["expiresAt"] = json!((t + TimeDelta::days(days * count)).to_rfc3339());
            }
        }
        Ok(done)
    }

    fn term_price(&mut self, id: i64, term: &str) -> i64 {
        let Some(s) = self.service(id) else { return 0 };
        let price = s["price"].as_f64().unwrap_or(0.0);
        if s["paymentTerm"] == term {
            return price as i64;
        }
        TERMS.iter().find(|(t, _)| *t == term).map_or(price, |(_, k)| (price * k).round()) as i64
    }

    fn stats(id: i64, stat: &str) -> Value {
        let minute = Utc::now().timestamp() / 60;
        let (base, wave) = if stat == "cpu_usage" { (28.0, 16.0) } else { (54.0, 5.0) };
        let points = (0..60).map(|i| {
            let t = (minute - 59 + i + id * 17) as f64;
            let noise = ((t * 12.9898).sin() * 43_758.545).fract();
            json!((base + wave * (t / 9.0).sin() + wave * 0.5 * noise + (id % 5) as f64 * 3.0).clamp(1.0, 99.0))
        });
        json!({"data": points.collect::<Vec<_>>()})
    }

    fn expiring(&self) -> Value {
        let soon = Utc::now() + TimeDelta::days(7);
        list(self.services.iter().filter_map(|s| {
            let t = chrono::DateTime::parse_from_rfc3339(s["expiresAt"].as_str()?).ok()?;
            (t < soon).then(|| {
                json!({"id": s["id"], "serviceName": s["name"], "ip": s["ip"], "price": s["price"],
                    "paymentTerm": s["paymentTerm"], "expiresAt": s["expiresAt"]})
            })
        }))
    }

    pub fn handle(
        &mut self,
        method: &str,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> (u16, String) {
        self.tick();
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let empty = json!({});
        let body = body.unwrap_or(&empty);
        let reply = match method {
            "GET" => Ok(self.read(&parts, query)),
            _ => self.write(method, &parts, body),
        };
        match reply {
            Ok(v) => (200, v.to_string()),
            Err((code, message)) => (code, json!({"message": message}).to_string()),
        }
    }

    fn read(&mut self, parts: &[&str], query: &[(&str, String)]) -> Value {
        let arg = |k: &str| query.iter().find(|(q, _)| *q == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let num = |s: &str| s.parse::<i64>().unwrap_or(0);
        match parts {
            ["accounts", "me"] => self.account.clone(),
            ["billing", "transactions"] => list(self.transactions.clone()),
            ["billing", "payment-methods"] => list([
                json!({"slug": "card", "name": "Bank card", "group": "card", "min": 500, "max": 100_000, "fee": 0, "order": 1}),
                json!({"slug": "paypal", "name": "PayPal", "group": "online", "min": 500, "max": 100_000, "fee": 4, "order": 2}),
                json!({"slug": "usdt", "name": "USDT (TRC20)", "group": "crypto", "min": 500, "fee": 0, "order": 3}),
            ]),
            ["billing", "invoices", id] => {
                self.invoices.iter().find(|i| id_of(i) == num(id)).cloned().unwrap_or_default()
            }
            ["billing", "recurrent-payments", "config"] => self.autopay.clone().unwrap_or_default(),
            ["account", "payment-methods"] => list(self.methods.clone()),
            ["consent", "me"] => json!([{"type": "recurrent_payments", "needsDecision": !self.accepted_terms,
                "document": {"url": "https://host.invalid/recurring-payments.pdf"}}]),
            ["withdraws"] => list(self.withdrawals.clone()),
            ["withdraws", "methods"] => json!([
                {"id": 5, "name": "USDT (TRC20)", "min": 1000, "fee": 2, "fixedFee": "1 USDT", "payload": {"type": "crypto"}},
                {"id": 6, "name": "Bank card", "min": 500, "fee": 4, "payload": {"type": "card"}}
            ]),
            ["api-keys"] => list(self.api_keys.clone()),
            ["sessions"] => list(self.sessions.clone()),
            ["notifications"] => list(self.notifications.clone()),
            ["bonuses"] => list(self.bonuses.clone()),
            ["referral-programs"] => json!({"code": "john-doe", "percent": 0.15, "monthlyEarned": 1184,
                "total": {"registrations": 37, "activeReferrals": 14, "earned": 12_640, "pendingReward": 215}}),
            ["referral-programs", "tiers"] => json!({"tiers": [{"volume": 0, "percent": 0.15},
                {"volume": 20_000, "percent": 0.2}, {"volume": 100_000, "percent": 0.25}]}),
            ["referral-programs", "daily-stats"] => list((0..31).map(|i| {
                let t = f64::from(i);
                json!({"date": ago(i64::from(30 - i), 0)[..10].to_string(), "earned": (600.0 + t * 19.0 + (t / 2.5).sin() * 90.0).round()})
            })),
            ["referral-programs", "history"] => list([
                json!({"id": 1, "action": "payment", "targetId": "service:88", "earned": 133, "createdAt": ago(0, 7), "email": "ma*****@ho***.invalid"}),
                json!({"id": 2, "action": "registration", "targetId": "account:37", "earned": 0, "createdAt": ago(1, 1), "email": "ki*****@ho***.invalid"}),
                json!({"id": 3, "action": "payment", "targetId": "service:71", "earned": 253, "createdAt": ago(2, 9), "email": "al*****@ho***.invalid"}),
            ]),
            ["services"] => list(self.services.clone()),
            ["services", "expiring"] => self.expiring(),
            ["services", "types"] => list([
                json!({"slug": "vps", "name": "VPS"}),
                json!({"slug": "hicpu", "name": "Hi-CPU"}),
                json!({"slug": "dedicated", "name": "Dedicated"}),
                json!({"slug": "storage", "name": "Storage"}),
                json!({"slug": "domain", "name": "Domains"}),
            ]),
            ["services", "limits"] => list([
                json!({"id": 1, "name": "VPS", "available": 20, "used": 6, "paymentTerms": ["month"]}),
                json!({"id": 2, "name": "Hourly VPS", "available": 5, "used": 0, "paymentTerms": ["hour"]}),
            ]),
            ["services", "ssh-keys"] => list(self.keys.clone()),
            ["services", "products"] => list(plans()),
            ["services", "groups"] => list(GROUPS.iter().map(|g| json!({"id": g.0, "name": g.1}))),
            ["services", "operating-systems"] => list([
                json!({"slug": "ubuntu_2404", "name": "Ubuntu 24.04"}),
                json!({"slug": "debian_12", "name": "Debian 12"}),
                json!({"slug": "almalinux_9", "name": "AlmaLinux 9"}),
                json!({"slug": "windows_2022", "name": "Windows Server 2022"}),
            ]),
            ["services", "operating-systems", "recipes"] => list([
                json!({"slug": "docker", "name": "Docker"}),
                json!({"slug": "nginx", "name": "Nginx"}),
                json!({"slug": "wordpress", "name": "WordPress"}),
            ]),
            ["services", "orders", "price"] => {
                let p = plan(num(&arg("productId"))).unwrap_or_default();
                let price = p["prices"]["base"][arg("paymentTerm")].as_f64().unwrap_or(0.0);
                let total = (price * num(&arg("termCount")).max(1) as f64).round();
                json!({"totalPrice": total, "prolongPrice": price, "totalPriceWithBackups": (total * 1.2).round(),
                    "prolongPriceWithBackups": (price * 1.2).round(), "availability": {"status": "ok"}})
            }
            ["services", id] => self.service(num(id)).map(|s| s.clone()).unwrap_or_default(),
            ["services", id, "prices"] => {
                let id = num(id);
                if self.service(id).is_some_and(|s| s["paymentTerm"] == "year") {
                    return json!({"prices": {"year": self.term_price(id, "year")}});
                }
                let prices: serde_json::Map<String, Value> = TERMS
                    .iter()
                    .filter(|(t, _)| *t != "hour")
                    .map(|(t, _)| ((*t).to_string(), json!(self.term_price(id, t))))
                    .collect();
                json!({ "prices": prices })
            }
            ["services", id, "price"] => {
                let price = self.service(num(id)).and_then(|s| s["price"].as_i64()).unwrap_or(0);
                json!({"totalPrice": price, "prolongPrice": price, "discount": 0,
                    "items": [{"slug": "base", "price": price - 150, "count": 1}, {"slug": "ipv4", "price": 150, "count": 1}]})
            }
            ["services", id, "stats", stat] => Self::stats(num(id), stat),
            ["services", id, "backups"] => of(&self.backups, num(id)),
            ["services", _, "backups", "price"] => json!({"price": 149}),
            ["services", id, "networks", "ipv4"] => of(&self.ips, num(id)),
            ["services", _, "networks", "ipv4", "price"] => {
                json!({"installPrice": 112, "price": 150, "changePrice": 199})
            }
            ["services", id, "networks", "ipv6"] => {
                let id = num(id);
                list([json!({"key": "v6", "value": format!("2001:db8:{id:x}::"), "prefix": 64,
                    "gateway": "fe80::1", "ips": [format!("2001:db8:{id:x}::1")]})])
            }
            ["services", _, "change-product"] => {
                let price = plan(num(&arg("productId"))).and_then(|p| p["prices"]["base"]["month"].as_i64()).unwrap_or(0);
                json!({"price": price * 2 / 5, "totalPriceAfterChange": price})
            }
            ["services", id, "resources"] => {
                let p = self.service(num(id)).map(|s| (s["parameters"].clone(), s["product"]["parameters"].clone()));
                let (now, base) = p.unwrap_or_default();
                let r = |k: &str, max: i64| {
                    let b = base[k].as_i64().unwrap_or(0);
                    json!({"base": b, "current": now[k].as_i64().unwrap_or(b) - b, "max": max})
                };
                json!({"cpu": r("cpu", 8), "ram": r("ram", 32), "rom": r("rom", 4)})
            }
            ["domains"] => list(self.domains.clone()),
            ["domains", "nameservers"] => json!({"items": ["ns1.host.invalid", "ns2.host.invalid"]}),
            ["domains", "record-types"] => list(
                [
                    ("A", "IPv4 address"),
                    ("AAAA", "IPv6 address"),
                    ("CNAME", "Alias of another name"),
                    ("MX", "Mail server"),
                    ("TXT", "Text"),
                    ("SRV", "Service location"),
                    ("CAA", "Certificate authorities"),
                ]
                .map(|(n, d)| json!({"name": n, "description": d})),
            ),
            ["domains", id, "records"] => of(&self.records, num(id)),
            ["support", "tickets"] => {
                let by = |state: &str| -> Vec<Value> {
                    self.tickets.iter().filter(|t| t["state"] == state).cloned().collect()
                };
                let unread: i64 = self.tickets.iter().filter_map(|t| t["unreadCount"].as_i64()).sum();
                json!({"open": by("open"), "solved": by("solved"), "closed": by("closed"), "totalUnread": unread})
            }
            ["support", "tickets", id, "messages"] => of(&self.messages, num(id)),
            ["support", "average-response-time"] => json!(540),
            ["support", "categories"] => list([
                json!({"id": 1, "name": "Servers", "isAvailable": true}),
                json!({"id": 2, "name": "Billing", "isAvailable": true}),
                json!({"id": 3, "name": "Domains", "isAvailable": true}),
            ]),
            ["system", "alerts"] => json!([{"id": 1, "slots": ["home"], "title": "Maintenance in Amsterdam",
                "body": "Network works tonight from 02:00 to 03:00, short interruptions are possible."}]),
            _ => json!({}),
        }
    }

    fn write(&mut self, method: &str, parts: &[&str], body: &Value) -> Reply {
        let num = |s: &str| s.parse::<i64>().unwrap_or(0);
        match (method, parts) {
            ("PATCH", ["accounts", "me"]) => merge(&mut self.account, body),
            ("POST", ["billing", "invoices"]) => {
                let id = self.id();
                let mut payload = json!({"url": format!("https://pay.host.invalid/i/{id}")});
                if body["method"] == "usdt" {
                    payload = json!({"address": "TDemoDemoDemoDemoDemoDemoDemoDemo1", "currency": "USDT",
                        "amount": format!("{:.2}", body["amount"].as_f64().unwrap_or(0.0) / 92.0)});
                }
                let v = json!({"id": id, "status": "created", "amount": body["amount"], "payload": payload});
                self.invoices.push(v.clone());
                self.after(Duration::from_secs(6), Event::Paid(id));
                return Ok(v);
            }
            ("POST" | "PATCH", ["billing", "recurrent-payments", _]) => self.autopay = Some(body.clone()),
            ("DELETE", ["billing", "recurrent-payments"]) => self.autopay = None,
            ("POST", ["consent"]) => self.accepted_terms = true,
            ("POST", ["account", "payment-methods"]) => {
                let id = format!("pm-{}", self.id());
                let slug = body["paymentMethodSlug"].clone();
                self.methods.push(json!({"id": id, "status": "active", "paymentMethodSlug": slug}));
                return Ok(json!({"confirmationUrl": format!("https://pay.host.invalid/link/{id}")}));
            }
            ("DELETE", ["account", "payment-methods", id]) => self.methods.retain(|m| m["id"] != *id),
            ("POST", ["withdraws"]) => {
                let id = self.id();
                let amount = body["amount"].as_i64().unwrap_or(0);
                let left = self.account["withdrawBalance"].as_i64().unwrap_or(0) - amount;
                self.account["withdrawBalance"] = json!(left);
                let to_balance = body["methodId"].is_null();
                if to_balance {
                    self.pay("replenishment", amount, None);
                }
                let (status, name) = if to_balance { ("success", "balance") } else { ("pending", "USDT") };
                self.withdrawals.insert(
                    0,
                    json!({"id": id, "amount": amount, "status": status, "method": name, "createdAt": at(TimeDelta::zero())}),
                );
            }
            ("POST", ["bonuses", id, "activate"]) => {
                if let Some(b) = self.bonuses.iter_mut().find(|b| id_of(b) == num(id)) {
                    b["isActivated"] = json!(true);
                }
            }
            ("POST", ["promo", "giftcodes", _, "use"]) => {
                let id = self.id();
                let bonus = json!({"id": id, "typeSlug": "discount", "payload": {"value": 0.2}, "isActivated": false,
                    "isExpired": false});
                self.bonuses.insert(0, bonus.clone());
                return Ok(json!({ "grantedBonus": bonus }));
            }
            ("POST", ["api-keys"]) => {
                let id = self.id();
                self.api_keys.push(json!({"id": id, "name": body["name"], "ips": body["ips"], "isActive": true,
                    "createdAt": at(TimeDelta::zero())}));
                return Ok(json!({"id": id, "name": body["name"], "token": "demo_3f9a1c7be24d8056a9e1"}));
            }
            ("PATCH", ["api-keys", id]) => {
                if let Some(k) = self.api_keys.iter_mut().find(|k| id_of(k) == num(id)) {
                    merge(k, body);
                }
            }
            ("DELETE", ["api-keys", id]) => self.api_keys.retain(|k| id_of(k) != num(id)),
            ("DELETE", ["sessions", "other"]) => self.sessions.retain(|s| s["isCurrent"] == true),
            ("DELETE", ["sessions", id]) => self.sessions.retain(|s| id_of(s) != num(id)),
            ("POST", ["notifications", "read"]) => {
                self.notifications.iter_mut().for_each(|n| n["isRead"] = json!(true));
            }
            ("POST", ["notifications", id, "read"]) => {
                if let Some(n) = self.notifications.iter_mut().find(|n| id_of(n) == num(id)) {
                    n["isRead"] = json!(true);
                }
            }
            ("POST", ["files"]) => return Err((403, "Uploads are off in the demo")),
            (_, ["services", rest @ ..]) => return self.write_service(method, rest, body),
            (_, ["domains", rest @ ..]) => return self.write_domain(method, rest, body),
            (_, ["support", "tickets", rest @ ..]) => self.write_ticket(rest, body),
            _ => {}
        }
        Ok(json!({}))
    }

    fn write_service(&mut self, method: &str, parts: &[&str], body: &Value) -> Reply {
        let id = parts.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        match (method, parts) {
            ("POST", ["ssh-keys"]) => {
                let id = self.id();
                let mut k = body.clone();
                merge(&mut k, &json!({"id": id, "createdAt": at(TimeDelta::zero())}));
                self.keys.push(k);
            }
            ("PATCH", ["ssh-keys", key]) => {
                if let Some(k) = self.keys.iter_mut().find(|k| id_of(k).to_string() == *key) {
                    merge(k, body);
                }
            }
            ("DELETE", ["ssh-keys", key]) => self.keys.retain(|k| id_of(k).to_string() != *key),
            ("POST", ["prolong", "bulk"]) => {
                for i in body["items"].as_array().into_iter().flatten() {
                    let term = i["paymentTerm"].as_str().unwrap_or("month");
                    self.prolong(i["serviceId"].as_i64().unwrap_or(0), term, 1)?;
                }
            }
            ("POST", ["orders"]) => {
                let o = &body["orders"][0];
                let plan_id = o["productId"].as_i64().unwrap_or(0);
                let term = o["term"].as_str().unwrap_or("month");
                let p = plan(plan_id).ok_or((404, "Plan not found"))?;
                let backups = o["backups"] == true;
                let k = if backups { 1.2 } else { 1.0 };
                let price = (p["prices"]["base"][term].as_f64().unwrap_or(0.0) * k).round() as i64;
                let id = self.id();
                let done = self.buy("order", price * o["termCount"].as_i64().unwrap_or(1), Some(id))?;
                let ip = format!("345.12.678.{}", 130 + id % 100);
                let name = o["name"].as_str().unwrap_or("server");
                let mut s = server(id, name, plan_id, o["parameters"]["os"].as_str().unwrap_or("debian_12"), &ip, 30);
                merge(
                    &mut s,
                    &json!({"status": "activation_wait", "ip": "", "price": price, "paymentTerm": term,
                        "createdAt": at(TimeDelta::zero()), "autoProlong": o["autoProlong"], "backups": backups,
                        "currentTask": {"slug": "create", "name": "Creating", "status": "running"}}),
                );
                self.ips.push((id, address(&ip, &format!("{name}.host.invalid"))));
                self.services.insert(0, s);
                self.after(TASK, Event::TaskDone { service: id, set: json!({"status": "active", "ip": ip}) });
                return Ok(done);
            }
            ("PATCH", [_]) => {
                if let Some(s) = self.service(id) {
                    merge(s, body);
                }
            }
            ("DELETE", [_]) => self.services.retain(|s| id_of(s) != id),
            ("POST", [_, "ctl", action]) => {
                let (name, status) = match *action {
                    "suspend" => ("Powering off", "suspended"),
                    "resume" => ("Powering on", "active"),
                    _ => ("Restarting", "active"),
                };
                return self.task(id, name, json!({ "status": status }));
            }
            ("POST", [_, "reinstall"]) => {
                return self.task(
                    id,
                    "Reinstalling the OS",
                    json!({"parameters": {"os": body["os"]},
                    "secureParameters": {"password": body["password"]}}),
                );
            }
            ("POST", [_, "change-password"]) => {
                return self.task(
                    id,
                    "Changing the password",
                    json!({"secureParameters": {"password": body["password"]}}),
                );
            }
            ("POST", [_, "rescue"]) => return self.task(id, "Booting rescue", json!({"status": "rescue"})),
            ("POST", [_, "rescue", "leave"]) => return self.task(id, "Leaving rescue", json!({"status": "active"})),
            ("POST", [_, "remote", "vnc"]) => {
                return Ok(json!({"address": "vnc.host.invalid:5907", "password": "q8Zt4kLp"}));
            }
            ("POST", [_, "goto"]) => return Ok(json!({"link": "https://panel.host.invalid/login?token=demo"})),
            ("POST", [_, "prolong"]) => {
                let term = body["paymentTerm"].as_str().unwrap_or("month");
                return self.prolong(id, term, body["count"].as_i64().unwrap_or(1));
            }
            ("POST", [_, "change-product"]) => {
                let p = plan(body["productId"].as_i64().unwrap_or(0)).ok_or((404, "Plan not found"))?;
                let price = p["prices"]["base"]["month"].as_i64().unwrap_or(0);
                let done = self.buy("change_product", price * 2 / 5, Some(id))?;
                let set = json!({"product": p, "parameters": p["parameters"], "price": price});
                self.task(id, "Changing the plan", set)?;
                return Ok(done);
            }
            ("POST", [_, "additional-resources", rest @ ..]) => {
                let base = self.service(id).map(|s| {
                    (s["product"]["parameters"].clone(), s["parameters"].clone(), s["price"].as_i64().unwrap_or(0))
                });
                let (base, now, price) = base.ok_or((404, "Service not found"))?;
                let mut set = json!({});
                let mut more = 0;
                for (key, unit) in [("cpu", 150), ("ram", 90), ("rom", 4)] {
                    let b = base[key].as_i64().unwrap_or(0);
                    let total = b + body["additionalResources"][key].as_i64().unwrap_or(0);
                    more += (total - now[key].as_i64().unwrap_or(b)).max(0) * unit;
                    set[key] = json!(total);
                }
                if !rest.is_empty() {
                    return Ok(
                        json!({"oneTimePayment": more * 7 / 10, "priceIncrease": more, "totalPrice": price + more,
                        "availability": {"status": "ok"}}),
                    );
                }
                let done = self.buy("edit_resources", more * 7 / 10, Some(id))?;
                self.task(id, "Adding resources", json!({"parameters": set, "price": price + more}))?;
                return Ok(done);
            }
            ("POST", [_, "networks", "ipv4"]) => {
                let done = self.buy("buy", 112, Some(id))?;
                let ip = format!("345.12.678.{}", 30 + self.id() % 40);
                self.ips.push((id, address(&ip, body["domain"].as_str().unwrap_or_default())));
                return Ok(done);
            }
            ("POST", [_, "networks", "ipv4", key, action]) => {
                if *action == "change" {
                    self.buy("buy", 199, Some(id))?;
                }
                let new = address(&format!("345.12.678.{}", 30 + self.id() % 40), "");
                let Some((_, ip)) = self.ips.iter_mut().find(|(s, i)| *s == id && i["key"] == *key) else {
                    return Err((404, "Address not found"));
                };
                match *action {
                    "edit-ptr" => ip["domain"] = body["domain"].clone(),
                    "change" => {
                        let (old, value) = (ip["value"].clone(), new["value"].clone());
                        *ip = new;
                        if let Some(s) = self.service(id).filter(|s| s["ip"] == old) {
                            s["ip"] = value;
                        }
                    }
                    _ => {
                        let value = ip["value"].clone();
                        if let Some(s) = self.service(id) {
                            s["ip"] = value;
                        }
                    }
                }
            }
            ("POST", [_, "backups"]) => {
                let backup = self.id();
                self.backups.insert(
                    0,
                    (id, json!({"id": backup, "name": body["name"], "status": "creating", "createdAt": at(TimeDelta::zero())})),
                );
                self.after(TASK, Event::BackupReady { service: id, backup });
            }
            ("POST", [_, "backups", "enable"]) => {
                self.buy("buy", 149, Some(id))?;
                if let Some(s) = self.service(id) {
                    s["backups"] = json!(true);
                }
            }
            ("POST", [_, "backups", "disable"]) => {
                if let Some(s) = self.service(id) {
                    s["backups"] = json!(false);
                }
            }
            (_, [_, "backups", "schedule"]) => {
                if let Some(s) = self.service(id) {
                    s["schedule"] = if method == "DELETE" { Value::Null } else { body.clone() };
                }
            }
            ("POST", [_, "backups", _, "restore"]) => return self.task(id, "Restoring the backup", json!({})),
            ("DELETE", [_, "backups", backup]) => {
                self.backups.retain(|(s, b)| *s != id || id_of(b).to_string() != *backup);
            }
            ("POST", [_, "command", "ns.change"]) => {
                if let Some(s) = self.service(id) {
                    s["parameters"]["ns"] = body["ns"].clone();
                }
            }
            _ => {}
        }
        Ok(json!({}))
    }

    fn write_domain(&mut self, method: &str, parts: &[&str], body: &Value) -> Reply {
        let id = parts.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        match (method, parts) {
            ("POST", []) => {
                let d = json!({"id": self.id(), "name": body["name"], "status": "pending_verification",
                    "verificationToken": "aeza-verify-7c1f09", "createdAt": at(TimeDelta::zero())});
                self.domains.push(d.clone());
                return Ok(d);
            }
            ("POST", ["check-delegation"]) => return Ok(json!({"delegated": true})),
            ("DELETE", [_]) => self.domains.retain(|d| id_of(d) != id),
            ("POST", [_, "verify"]) => {
                let d = self.domains.iter_mut().find(|d| id_of(d) == id).ok_or((404, "Domain not found"))?;
                d["status"] = json!("active");
                return Ok(d.clone());
            }
            ("POST", [_, "records"]) => {
                let mut r = body.clone();
                r["id"] = json!(self.id());
                self.records.push((id, r));
            }
            ("PATCH", [_, "records", record]) => {
                if let Some((_, r)) = self.records.iter_mut().find(|(_, r)| id_of(r).to_string() == *record) {
                    merge(r, body);
                }
            }
            ("DELETE", [_, "records", record]) => self.records.retain(|(_, r)| id_of(r).to_string() != *record),
            _ => {}
        }
        Ok(json!({}))
    }

    fn write_ticket(&mut self, parts: &[&str], body: &Value) {
        let mut id = parts.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        if parts.is_empty() {
            id = self.id();
            self.tickets.insert(
                0,
                json!({"id": id, "name": body["name"], "unreadCount": 0, "serviceId": body["serviceId"], "state": "open"}),
            );
        }
        match parts {
            [] | [_, "messages"] => {
                let message = self.id();
                self.messages.push((
                    id,
                    json!({"id": message, "role": "user", "author": {"name": "John Doe"}, "body": body["body"],
                        "reaction": "none", "files": [], "createdAt": at(TimeDelta::zero())}),
                ));
                self.after(Duration::from_secs(7), Event::SupportReply(id));
            }
            [_, "messages", message, "reaction"] => {
                if let Some((_, m)) = self.messages.iter_mut().find(|(_, m)| id_of(m).to_string() == *message) {
                    m["reaction"] = body["reaction"].clone();
                }
            }
            [_, action] => {
                if let Some(t) = self.tickets.iter_mut().find(|t| id_of(t) == id) {
                    match *action {
                        "read" => t["unreadCount"] = json!(0),
                        "archive" => t["state"] = json!("solved"),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn delay(method: &str, path: &str) -> Duration {
    let spread = path.bytes().map(u64::from).sum::<u64>() % 140;
    Duration::from_millis(if method == "GET" { 90 } else { 260 } + spread)
}
