use std::collections::VecDeque;

use clap::{CommandFactory, Parser};
use serde_json::{Value, json};

use super::{
    args::{Cli, Cmd},
    man::{completions, man_page},
    out::Io,
    run::{run, services_json, services_table},
};
use crate::{
    api::models::Service,
    config::{Config, temp_path},
    testutil::{Mock, Req, ok},
};

#[derive(Default)]
struct Fake {
    out: String,
    err: String,
    answers: VecDeque<String>,
    terminal: bool,
    stdin: String,
    asked: Vec<String>,
}

impl Io for Fake {
    fn out(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn note(&mut self, text: &str) {
        self.err.push_str(text);
        self.err.push('\n');
    }

    fn ask(&mut self, prompt: &str) -> Option<String> {
        self.asked.push(prompt.to_string());
        if !self.terminal {
            return None;
        }
        Some(self.answers.pop_front().unwrap_or_default())
    }

    fn stdin(&mut self) -> std::io::Result<String> {
        Ok(std::mem::take(&mut self.stdin))
    }
}

fn list(v: Value) -> (u16, String) {
    let total = v.as_array().map_or(0, Vec::len);
    ok(&json!({ "items": v, "total": total }))
}

fn service(id: i64, name: &str) -> Value {
    json!({"id": id, "name": name, "status": "active", "ip": "203.0.113.10", "productName": "VIEs-1",
           "typeSlug": "vps", "price": 45000, "paymentTerm": "month", "autoProlong": true,
           "expiresAt": "2099-01-01T00:00:00Z", "backups": true,
           "schedule": {"type": "weekly", "limit": 3, "weekDay": 7}})
}

fn routes(r: &Req, _: usize) -> (u16, String) {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/services") => list(json!([service(1, "web-1"), service(2, "db"), service(3, "db")])),
        ("GET", "/services/1") => ok(&service(1, "web-1")),
        ("GET", "/accounts/me") => ok(&json!({"balance": 100000, "bonusBalance": 500, "currency": "EUR"})),
        ("GET", "/services/1/prices") => ok(&json!({"prices": {"month": 45000, "year": 475200}})),
        ("GET", "/services/1/backups/price") => ok(&json!({"price": 9900})),
        ("GET", "/services/1/backups") => {
            list(json!([{"id": 5, "name": "nightly", "status": "active", "size": 1073741824}]))
        }
        ("GET", "/services/operating-systems") => {
            list(json!([{"slug": "ubuntu_2404", "name": "Ubuntu 24.04"}, {"slug": "debian_12", "name": "Debian 12"}]))
        }
        ("GET", "/services/operating-systems/recipes") => list(json!([{"slug": "docker", "name": "Docker"}])),
        ("GET", "/services/ssh-keys") => list(json!([{"id": 3, "name": "laptop", "publicKey": "ssh-ed25519 AAA"}])),
        ("GET", "/services/1/networks/ipv4") => {
            list(json!([{"key": "k1", "value": "203.0.113.10", "domain": "web.example.invalid"}]))
        }
        ("GET", "/services/1/networks/ipv6") => list(json!([])),
        ("GET", "/domains") => list(json!([{"id": 9, "name": "example.invalid", "status": "active"}])),
        ("GET", "/domains/9/records") => list(json!([
            {"id": 41, "type": "MX", "name": "@", "content": "mail.example.invalid", "ttl": 3600,
             "priority": 10, "isEnabled": true, "note": "keep"}
        ])),
        ("GET", "/billing/transactions") => list(json!([
            {"id": 1, "amount": -45000, "type": "prolong", "status": "performed", "createdAt": "2026-12-01T10:00:00Z"}
        ])),
        ("POST", "/services/1/prolong") => ok(&json!({"invoice": {"status": "performed"}})),
        ("POST" | "PUT" | "PATCH" | "DELETE", _) => ok(&json!({})),
        _ => (404, String::new()),
    }
}

fn no_prices(r: &Req, n: usize) -> (u16, String) {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/services/1/prices") => ok(&json!({"prices": {}})),
        ("GET", "/services/1/backups/price") => ok(&json!({})),
        _ => routes(r, n),
    }
}

struct Run {
    mock: Mock,
    io: Fake,
    result: anyhow::Result<()>,
}

impl Run {
    fn error(&self) -> String {
        self.result.as_ref().err().map(|e| format!("{e:#}")).unwrap_or_default()
    }

    fn posts(&self) -> Vec<Req> {
        self.mock.requests().into_iter().filter(|r| r.method != "GET").collect()
    }
}

async fn azc_with(handler: fn(&Req, usize) -> (u16, String), args: &[&str], io: Fake) -> Run {
    let mock = Mock::start(handler).await;
    let mut cfg = Config::load_from(&temp_path("cli")).unwrap();
    cfg.base_url = Some(mock.url.clone());
    let mut argv = vec!["azc", "--api-key", "test-key"];
    argv.extend_from_slice(args);
    let cli = Cli::try_parse_from(argv).unwrap();
    let mut io = io;
    let result = run(cli, cfg, &mut io).await;
    Run { mock, io, result }
}

async fn azc(args: &[&str]) -> Run {
    azc_with(routes, args, Fake::default()).await
}

fn answering(answers: &[&str]) -> Fake {
    Fake { terminal: true, answers: answers.iter().map(ToString::to_string).collect(), ..Fake::default() }
}

#[test]
fn cli_definition_is_valid() {
    Cli::command().debug_assert();
    let cli = Cli::try_parse_from(["azc", "-p", "work", "services", "--json"]).unwrap();
    assert_eq!(cli.profile.as_deref(), Some("work"));
    assert!(cli.json && matches!(cli.cmd, Some(Cmd::Services)));
    assert!(Cli::try_parse_from(["azc", "service", "renew", "web-1", "--count", "0"]).is_err());
    assert!(Cli::try_parse_from(["azc", "backup", "schedule", "web-1", "--off", "--keep", "2"]).is_err());
}

#[test]
fn services_output() {
    let list: Vec<Service> = serde_json::from_value(json!([
        {"id": 7, "name": "web-1", "status": "active", "ip": "1.2.3.4", "productName": "VIEs-1",
         "price": 45000, "paymentTerm": "month", "expiresAt": "garbage"}
    ]))
    .unwrap();
    let v = services_json(&list);
    assert_eq!(v[0]["id"], 7);
    assert_eq!(v[0]["price"], 450.0);
    assert_eq!(v[0]["product"], "VIEs-1");
    let t = services_table(&list);
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("ID"));
    assert!(lines[1].contains("web-1") && lines[1].contains("active") && lines[1].ends_with("garbage"));
}

#[tokio::test]
async fn finds_services_by_name_or_id() {
    let r = azc(&["service", "show", "WEB-1"]).await;
    assert!(r.result.is_ok(), "{}", r.error());
    assert!(r.io.out.contains("Paid until") && r.io.out.contains("every week on Sunday, keep 3"), "{}", r.io.out);
    let r = azc(&["--json", "service", "show", "1"]).await;
    let v: Value = serde_json::from_str(&r.io.out).unwrap();
    assert_eq!(v["name"], "web-1");
    assert!(azc(&["service", "show", "db"]).await.error().contains("use the ID: 2, 3"));
    assert!(azc(&["service", "show", "nope"]).await.error().contains("no service «nope»"));
}

#[tokio::test]
async fn questions_guard_changes() {
    let r = azc(&["service", "restart", "web-1"]).await;
    assert!(r.error().contains("--yes"), "{}", r.error());
    assert!(r.posts().is_empty());

    let r = azc_with(routes, &["service", "restart", "web-1"], answering(&["n"])).await;
    assert!(r.error().contains("cancelled"));
    assert!(r.posts().is_empty());

    let r = azc_with(routes, &["service", "stop", "web-1", "--force"], answering(&["y"])).await;
    assert!(r.result.is_ok(), "{}", r.error());
    assert!(r.io.asked[0].starts_with("Force power off web-1?"));
    assert_eq!(r.mock.last("POST", "/services/1/ctl/suspend").unwrap().json(), json!({"force": true}));

    let r = azc(&["--yes", "service", "restart", "web-1"]).await;
    assert_eq!(r.mock.last("POST", "/services/1/ctl/restart").unwrap().json(), json!({"force": false}));
}

#[tokio::test]
async fn renewal_shows_the_price_and_needs_one() {
    let r = azc_with(routes, &["service", "renew", "web-1", "--count", "2"], answering(&["y"])).await;
    assert!(r.result.is_ok(), "{}", r.error());
    assert!(r.io.asked[0].contains("900.00"), "{:?}", r.io.asked);
    assert_eq!(
        r.mock.last("POST", "/services/1/prolong").unwrap().json(),
        json!({"method": "balance", "paymentTerm": "month", "count": 2})
    );

    let r = azc(&["--yes", "service", "renew", "web-1", "--term", "week"]).await;
    assert!(r.error().contains("month, year"), "{}", r.error());
    assert!(r.posts().is_empty());

    for args in [["--yes", "service", "renew", "web-1"], ["--yes", "backup", "enable", "web-1"]] {
        let r = azc_with(no_prices, &args, Fake::default()).await;
        assert!(r.error().contains("no price"), "{}", r.error());
        assert!(r.posts().is_empty());
    }

    let r = azc(&["--yes", "backup", "enable", "web-1"]).await;
    assert!(r.io.out.contains("99.00"));
    assert!(r.mock.last("POST", "/services/1/backups/enable").is_some());
}

#[tokio::test]
async fn reinstall_needs_the_name_typed() {
    let args = ["service", "reinstall", "web-1", "--os", "debian 12", "--recipe", "docker", "--ssh-key", "laptop"];
    let r = azc_with(routes, &args, answering(&["web"])).await;
    assert!(r.error().contains("did not match"));
    assert!(r.posts().is_empty());

    let r = azc_with(routes, &args, answering(&["web-1"])).await;
    assert!(r.result.is_ok(), "{}", r.error());
    let body = r.mock.last("POST", "/services/1/reinstall").unwrap().json();
    assert_eq!(
        (&body["os"], &body["recipe"], &body["sshKeyIds"]),
        (&json!("debian_12"), &json!("docker"), &json!([3]))
    );
    assert_eq!(r.io.out.trim(), body["password"].as_str().unwrap());

    let io = Fake { stdin: "my-secret-pw\n".into(), ..Fake::default() };
    let r = azc_with(routes, &["--yes", "service", "password", "web-1", "--password-stdin"], io).await;
    assert_eq!(r.mock.last("POST", "/services/1/change-password").unwrap().json(), json!({"password": "my-secret-pw"}));
    assert!(azc(&["--yes", "service", "reinstall", "web-1", "--os", "windows"]).await.error().contains("azc os"));
}

#[tokio::test]
async fn backups_and_schedule() {
    let r = azc(&["backup", "list", "web-1"]).await;
    assert!(r.io.out.contains("nightly") && r.io.out.contains("1.0 GB"), "{}", r.io.out);
    let r = azc(&["--yes", "backup", "schedule", "web-1", "--every", "month", "--day", "15"]).await;
    assert_eq!(
        r.mock.last("POST", "/services/1/backups/schedule").unwrap().json(),
        json!({"type": "monthly", "limit": 3, "monthDay": 15})
    );
    let r = azc(&["backup", "schedule", "web-1", "--every", "week", "--day", "fri", "--keep", "2"]).await;
    assert!(r.io.out.contains("every week on Friday, keep 2"), "{}", r.io.out);
    assert!(azc(&["backup", "schedule", "web-1", "--keep", "2"]).await.error().contains("--every"));
    let r = azc_with(routes, &["backup", "restore", "web-1", "nightly"], answering(&["web-1"])).await;
    assert!(r.result.is_ok(), "{}", r.error());
    assert_eq!(r.posts().len(), 1);
    assert!(r.mock.last("POST", "/services/1/backups/5/restore").is_some());
}

#[tokio::test]
async fn dns_records() {
    let r = azc(&["dns", "list", "example.invalid."]).await;
    assert!(r.io.out.contains("10 mail.example.invalid"), "{}", r.io.out);
    let r = azc(&["dns", "add", "example.invalid", "a", "www", "203.0.113.10", "--ttl", "300"]).await;
    assert_eq!(
        r.mock.last("POST", "/domains/9/records").unwrap().json(),
        json!({"type": "A", "name": "www", "content": "203.0.113.10", "isEnabled": true, "ttl": 300})
    );
    let r = azc(&["dns", "set", "9", "41", "--content", "mx.example.invalid", "--disable"]).await;
    let req = r.posts().pop().unwrap();
    assert!(req.path.ends_with("/41"), "{}", req.path);
    assert_eq!(
        req.json(),
        json!({"type": "MX", "name": "@", "content": "mx.example.invalid", "isEnabled": false, "ttl": 3600,
               "priority": 10, "weight": null, "port": null, "note": "keep"})
    );
    let r = azc(&["dns", "delete", "example.invalid", "41"]).await;
    assert!(r.error().contains("--yes") && r.posts().is_empty());
}

#[tokio::test]
async fn ip_ssh_keys_and_money() {
    let r = azc(&["ip", "ptr", "web-1", "203.0.113.10", "mail.example.invalid."]).await;
    assert_eq!(
        r.mock.last("POST", "/services/1/networks/ipv4/k1/edit-ptr").unwrap().json(),
        json!({"domain": "mail.example.invalid"})
    );
    assert!(azc(&["ip", "ptr", "web-1", "198.51.100.1", "x"]).await.error().contains("azc ip list"));
    let io = Fake { stdin: "-----BEGIN OPENSSH PRIVATE KEY-----".into(), ..Fake::default() };
    let r = azc_with(routes, &["ssh-key", "add", "laptop", "-"], io).await;
    assert!(r.error().contains(".pub") && r.posts().is_empty());
    let r = azc(&["balance"]).await;
    assert!(r.io.out.contains("1 000.00") && r.io.out.contains("Bonuses"), "{}", r.io.out);
    let r = azc(&["--json", "transactions"]).await;
    let v: Value = serde_json::from_str(&r.io.out).unwrap();
    assert_eq!(v[0]["amount"], -450.0);
    let r = azc(&["transactions"]).await;
    assert!(r.io.out.contains("-450.00"), "{}", r.io.out);
}

#[test]
fn completions_and_manual() {
    for shell in [clap_complete::Shell::Bash, clap_complete::Shell::Zsh, clap_complete::Shell::Fish] {
        let mut out = Vec::new();
        completions(shell, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("azc") && text.contains("reinstall"), "{shell}");
    }
    let mut out = Vec::new();
    man_page(&mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    for needle in [".TH azc 1", "azc backup schedule", "ENVIRONMENT", "AEZA_API_KEY", "EXAMPLES", r"\-\-yes"] {
        assert!(text.contains(needle), "{needle} missing");
    }
}
