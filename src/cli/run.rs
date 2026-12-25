use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use super::{
    args::{
        AuthCmd, BackupCmd, Cli, Cmd, DnsCmd, DomainCmd, Every, IpCmd, OnOff, RecordOpts, ScheduleArgs, ServiceCmd,
        SshKeyCmd,
    },
    out::{Io, clean, pairs, table},
};
use crate::{
    api::{
        ApiError, Client,
        models::{Choice, DnsRecord, Domain, Service},
    },
    config::{Config, mask_key},
    tui::forms::gen_password,
    update, util, version,
};

const NO_PRICE: &str = "nothing was charged";

pub async fn run(cli: Cli, mut cfg: Config, io: &mut dyn Io) -> Result<()> {
    let profile = cli.profile.clone().unwrap_or_else(|| cfg.default_profile_name());
    cfg.forced_site = cli.site;
    let env_key = cli.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
    let cmd = cli.cmd.unwrap_or(Cmd::Tui);
    match cmd {
        Cmd::Auth(a) => return auth(a, &mut cfg, &profile, env_key, io).await,
        Cmd::Update => return check_update(io).await,
        Cmd::Tui | Cmd::Completions { .. } | Cmd::Man => return Ok(()),
        _ => {}
    }
    let Some(key) = env_key.or_else(|| cfg.api_key(&profile)) else {
        bail!("no API key: run `azc auth login` or set AEZA_API_KEY");
    };
    let c = Client::new(&cfg.api_url(&profile), &key)?;
    let mut ctx = Ctx { c, json: cli.json, yes: cli.yes, io };
    ctx.run(cmd).await
}

async fn auth(a: AuthCmd, cfg: &mut Config, profile: &str, env_key: Option<String>, io: &mut dyn Io) -> Result<()> {
    let base = cfg.api_url(profile);
    match a {
        AuthCmd::Login => {
            let key = match env_key {
                Some(k) => k,
                None => {
                    let prompt = format!("API key from {} for profile «{profile}»: ", cfg.site(profile).panel());
                    rpassword::prompt_password(prompt)?.trim().to_string()
                }
            };
            if key.is_empty() {
                bail!("the key is empty");
            }
            let acc = Client::new(&base, &key)?.account().await.context("checking the key")?;
            cfg.set_api_key(profile, &key);
            cfg.set_site(profile, cfg.site(profile));
            cfg.active_profile = Some(profile.to_string());
            cfg.save()?;
            io.out(&format!(
                "OK: {} · balance {} · saved profile «{profile}» → {}\n",
                acc.display_name(),
                util::money(acc.balance, acc.currency_code()),
                cfg.file().display()
            ));
        }
        AuthCmd::Status => {
            let mut text = format!("{}\n", cfg.file().display());
            if cfg.profiles.is_empty() {
                text.push_str("no profiles — run `azc auth login`\n");
            }
            for (name, p) in &cfg.profiles {
                let mark = if name == profile { "*" } else { " " };
                text.push_str(&format!("{mark} {name:<16} {:<8} {}\n", cfg.site(name).host(), mask_key(&p.api_key)));
            }
            if let Some(key) = env_key.or_else(|| cfg.api_key(profile)) {
                match Client::new(&base, &key)?.account().await {
                    Ok(a) => text.push_str(&format!(
                        "\nkey works: {} ({}), balance {}\n",
                        a.display_name(),
                        a.email,
                        util::money(a.balance, a.currency_code())
                    )),
                    Err(e) => text.push_str(&format!("\nkey rejected: {e}\n")),
                }
            }
            io.out(&text);
        }
        AuthCmd::Logout => {
            if cfg.profiles.remove(profile).is_none() {
                bail!("no such profile «{profile}»");
            }
            if cfg.active_profile.as_deref() == Some(profile) {
                cfg.active_profile = None;
            }
            cfg.save()?;
            io.out(&format!("removed profile «{profile}»\n"));
        }
    }
    Ok(())
}

async fn check_update(io: &mut dyn Io) -> Result<()> {
    let rel = update::Updater::github()?.latest().await?;
    if rel.is_newer_than(version::current()) {
        io.out(&format!(
            "update available: {} → {}\nto update, run:\n  {}\n",
            version::VERSION,
            rel.tag_name,
            rel.update_command()
        ));
    } else {
        io.out(&format!("up to date {} ({})\n", version::VERSION, rel.tag_name));
    }
    Ok(())
}

struct Ctx<'a> {
    c: Client,
    json: bool,
    yes: bool,
    io: &'a mut dyn Io,
}

fn pick<T>(list: Vec<T>, query: &str, what: &str, id: impl Fn(&T) -> i64, name: impl Fn(&T) -> &str) -> Result<T> {
    let query = query.trim();
    let wanted = query.trim_end_matches('.');
    let mut hits: Vec<T> = Vec::new();
    let mut by_name = Vec::new();
    for x in list {
        if query.parse::<i64>().is_ok_and(|n| n == id(&x)) {
            hits.push(x);
        } else if name(&x).trim_end_matches('.').eq_ignore_ascii_case(wanted) {
            by_name.push(x);
        }
    }
    if hits.is_empty() {
        hits = by_name;
    }
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => bail!("no {what} «{query}»: use its name or ID"),
        _ => {
            let ids: Vec<String> = hits.iter().map(|x| id(x).to_string()).collect();
            bail!("several {what}s are called «{query}», use the ID: {}", ids.join(", "))
        }
    }
}

fn money_error(e: ApiError) -> anyhow::Error {
    if e.is_uncertain() {
        anyhow!("{e}; it may have gone through: check Billing before you repeat")
    } else {
        anyhow!(e)
    }
}

fn paid(status: Option<String>) -> Result<()> {
    match status {
        Some(s) if s != "performed" => bail!("invoice {s}, not paid from the balance"),
        _ => Ok(()),
    }
}

fn find_choice(list: &[Choice], query: &str, what: &str, hint: &str) -> Result<String> {
    let q = query.trim();
    list.iter()
        .find(|c| c.value.eq_ignore_ascii_case(q))
        .or_else(|| list.iter().find(|c| c.label.eq_ignore_ascii_case(q)))
        .map(|c| c.value.clone())
        .ok_or_else(|| anyhow!("unknown {what} «{q}», see {hint}"))
}

fn week_day(s: &str) -> Option<u32> {
    let s = s.trim().to_lowercase();
    if let Ok(n) = s.parse::<u32>() {
        return (1..=7).contains(&n).then_some(n);
    }
    util::WEEK_DAYS.iter().position(|d| s.len() >= 3 && d.to_lowercase().starts_with(&s)).map(|i| i as u32 + 1)
}

fn schedule_text(s: &util::Schedule) -> String {
    let when = match s.kind.as_str() {
        "daily" => "every day".to_string(),
        "weekly" => {
            let day = util::WEEK_DAYS.get(s.week_day.saturating_sub(1) as usize).copied().unwrap_or("?");
            format!("every week on {day}")
        }
        "monthly" => format!("every month on day {}", s.month_day),
        other => other.to_string(),
    };
    format!("{when}, keep {}", s.limit.max(1))
}

fn read_password(io: &mut dyn Io, from_stdin: bool) -> Result<(String, bool)> {
    if !from_stdin {
        return Ok((gen_password(16), true));
    }
    let p = io.stdin()?.trim_end_matches(['\r', '\n']).to_string();
    if !(8..=32).contains(&p.chars().count()) {
        bail!("the password must be 8–32 characters");
    }
    Ok((p, false))
}

fn record_body(
    kind: &str,
    name: &str,
    content: &str,
    enabled: bool,
    opts: &RecordOpts,
    old: Option<&DnsRecord>,
) -> Value {
    let mut body = json!({ "type": kind, "name": name, "content": content, "isEnabled": enabled });
    let ttl = opts.ttl.or(old.map(|r| r.ttl).filter(|t| *t > 0));
    if let Some(ttl) = ttl {
        body["ttl"] = json!(ttl);
    }
    let keep = |new: Option<i64>, old: Option<i64>| new.or(old).map_or(Value::Null, |v| json!(v));
    body["priority"] = keep(opts.priority, old.and_then(|r| r.priority));
    body["weight"] = keep(opts.weight, old.and_then(|r| r.weight));
    body["port"] = keep(opts.port, old.and_then(|r| r.port));
    body["note"] = opts.note.clone().or_else(|| old.and_then(|r| r.note.clone())).map_or(Value::Null, Value::String);
    if old.is_none() {
        let obj = body.as_object_mut().expect("object");
        obj.retain(|_, v| !v.is_null());
    }
    body
}

impl Ctx<'_> {
    fn out(&mut self, text: impl AsRef<str>) {
        self.io.out(text.as_ref());
    }

    fn line(&mut self, text: impl AsRef<str>) {
        self.io.out(&format!("{}\n", text.as_ref()));
    }

    fn print_json(&mut self, v: &Value) -> Result<()> {
        let text = serde_json::to_string_pretty(v)?;
        self.line(text);
        Ok(())
    }

    fn confirm(&mut self, question: &str, details: &[String]) -> Result<()> {
        if self.yes {
            return Ok(());
        }
        for d in details {
            self.io.note(d);
        }
        match self.io.ask(&format!("{question} [y/N] ")) {
            None => bail!("{question} needs a yes: run it in a terminal or add --yes"),
            Some(a) if matches!(a.as_str(), "y" | "Y" | "yes") => Ok(()),
            Some(_) => bail!("cancelled, nothing was changed"),
        }
    }

    fn confirm_name(&mut self, question: &str, details: &[String], name: &str) -> Result<()> {
        if self.yes {
            return Ok(());
        }
        for d in details {
            self.io.note(d);
        }
        match self.io.ask(&format!("{question} Type {name} to confirm: ")) {
            None => bail!("{question} needs a confirmation: run it in a terminal or add --yes"),
            Some(a) if a == name => Ok(()),
            Some(_) => bail!("cancelled: the name did not match, nothing was changed"),
        }
    }

    async fn currency(&self) -> String {
        self.c.account().await.map(|a| a.currency_code().to_string()).unwrap_or_default()
    }

    async fn service(&self, query: &str) -> Result<Service> {
        let list = self.c.services().await?;
        let s = pick(list, query, "service", |s| s.id, |s| &s.name)?;
        Ok(self.c.service(s.id).await.unwrap_or(s))
    }

    async fn domain(&self, query: &str) -> Result<Domain> {
        pick(self.c.domains().await?, query, "domain", |d| d.id, |d| &d.name)
    }

    async fn run(&mut self, cmd: Cmd) -> Result<()> {
        match cmd {
            Cmd::Services => self.services().await,
            Cmd::Service(c) => self.service_cmd(c).await,
            Cmd::Backup(c) => self.backup_cmd(c).await,
            Cmd::Ip(c) => self.ip_cmd(c).await,
            Cmd::Domain(c) => self.domain_cmd(c).await,
            Cmd::Dns(c) => self.dns_cmd(c).await,
            Cmd::SshKey(c) => self.ssh_key_cmd(c).await,
            Cmd::Os => self.os().await,
            Cmd::Balance => self.balance().await,
            Cmd::Transactions { limit } => self.transactions(limit).await,
            Cmd::Tui | Cmd::Auth(_) | Cmd::Update | Cmd::Completions { .. } | Cmd::Man => Ok(()),
        }
    }

    async fn services(&mut self) -> Result<()> {
        let list = self.c.services().await?;
        if self.json {
            return self.print_json(&services_json(&list));
        }
        self.out(services_table(&list));
        Ok(())
    }

    async fn service_cmd(&mut self, cmd: ServiceCmd) -> Result<()> {
        match cmd {
            ServiceCmd::Show { service } => self.show(&service).await,
            ServiceCmd::Start { service } => {
                let s = self.service(&service).await?;
                self.c.ctl(s.id, "resume", false).await?;
                self.line(format!("{}: power on sent", s.title()));
                Ok(())
            }
            ServiceCmd::Restart { service, force } => {
                let s = self.service(&service).await?;
                let (q, d) = if force {
                    ("Hard reset", "Like pressing reset: unsaved data is lost.")
                } else {
                    ("Restart", "The server will reboot.")
                };
                self.confirm(&format!("{q} {}?", s.title()), &[d.into()])?;
                self.c.ctl(s.id, "restart", force).await?;
                self.line(format!("{}: {} sent", s.title(), q.to_lowercase()));
                Ok(())
            }
            ServiceCmd::Stop { service, force } => {
                let s = self.service(&service).await?;
                let (q, d) = if force {
                    ("Force power off", "Like pulling the plug: unsaved data is lost.")
                } else {
                    ("Power off", "The server will power off.")
                };
                self.confirm(&format!("{q} {}?", s.title()), &[d.into()])?;
                self.c.ctl(s.id, "suspend", force).await?;
                self.line(format!("{}: {} sent", s.title(), q.to_lowercase()));
                Ok(())
            }
            ServiceCmd::Rescue { service, leave } => {
                let s = self.service(&service).await?;
                let (q, d) = if leave {
                    ("Leave rescue mode on", "The server will boot from its disk.")
                } else {
                    ("Boot into rescue mode", "The server will reboot into the rescue system.")
                };
                self.confirm(&format!("{q} {}?", s.title()), &[d.into()])?;
                self.c.rescue(s.id, !leave).await?;
                self.line(format!("{}: sent", s.title()));
                Ok(())
            }
            ServiceCmd::Vnc { service } => {
                let s = self.service(&service).await?;
                let v = self.c.vnc(s.id).await?;
                if self.json {
                    return self.print_json(&json!({ "address": v.address, "password": v.password }));
                }
                self.out(pairs(&[("Address", v.address), ("Password", v.password)]));
                Ok(())
            }
            ServiceCmd::Password { service, password_stdin } => {
                let s = self.service(&service).await?;
                let (password, _) = read_password(self.io, password_stdin)?;
                self.confirm(
                    &format!("Change the root password on {}?", s.title()),
                    &["The server may be rebooted.".into()],
                )?;
                self.c.change_password(s.id, &password).await?;
                self.io.note(&format!("{}: root password changed", s.title()));
                self.print_secret("password", &password)
            }
            ServiceCmd::Reinstall { service, os, recipe, ssh_keys, password_stdin } => {
                self.reinstall(&service, &os, recipe.as_deref(), &ssh_keys, password_stdin).await
            }
            ServiceCmd::Renew { service, term, count } => self.renew(&service, term.as_deref(), count).await,
            ServiceCmd::AutoRenew { service, state } => {
                let s = self.service(&service).await?;
                let on = state == OnOff::On;
                self.c.edit_service(s.id, None, Some(on)).await?;
                self.line(format!("{}: auto-renewal {}", s.title(), if on { "on" } else { "off" }));
                Ok(())
            }
            ServiceCmd::Delete { service } => {
                let s = self.service(&service).await?;
                let name = s.title();
                let details = ["The service and all its data will be deleted. Irreversible.".to_string()];
                self.confirm_name(&format!("Delete service {name}?"), &details, &name)?;
                self.c.delete_service(s.id).await?;
                self.line(format!("{name}: deletion sent"));
                Ok(())
            }
        }
    }

    fn print_secret(&mut self, key: &str, value: &str) -> Result<()> {
        if self.json {
            return self.print_json(&json!({ key: value }));
        }
        self.line(value);
        Ok(())
    }

    async fn show(&mut self, query: &str) -> Result<()> {
        let s = self.service(query).await?;
        let cur = self.currency().await;
        let task = s.active_task().map(|t| format!("{} — {}", t.title(), util::task_status(&t.status).0));
        let backups = s.backups.map(|b| if b { "on" } else { "off" });
        let schedule = util::backup_schedule(&s.schedule).map(|x| schedule_text(&x));
        if self.json {
            let mut v = services_json(std::slice::from_ref(&s))[0].clone();
            v["createdAt"] = json!(s.created_at);
            v["task"] = json!(task);
            v["backups"] = json!(s.backups);
            v["backupSchedule"] = s.schedule.clone();
            return self.print_json(&v);
        }
        let mut rows = vec![
            ("ID", s.id.to_string()),
            ("Name", s.title()),
            ("Status", util::service_status(&s.status).0.to_string()),
        ];
        if let Some(t) = task {
            rows.push(("Task", t));
        }
        let kind = s.type_name();
        let plan = s.product_title();
        rows.push(("Plan", if kind.is_empty() { plan } else { format!("{plan} · {kind}") }));
        if let Some(l) = s.location_code.as_deref().map(util::location).filter(|l| !l.is_empty()) {
            rows.push(("Location", l));
        }
        if !s.ip.is_empty() {
            rows.push(("IP", s.ip.clone()));
        }
        rows.push(("Price", format!("{} / {}", util::money(s.price, &cur), util::term_label(&s.payment_term))));
        rows.push(("Auto-renewal", if s.auto_prolong { "on" } else { "off" }.into()));
        if let Some(b) = backups {
            rows.push(("Backups", schedule.map_or_else(|| b.to_string(), |x| format!("{b} · {x}"))));
        }
        rows.push(("Created", util::fmt_dt(&s.created_at)));
        if !s.expires_at.is_empty() {
            rows.push(("Paid until", format!("{} ({})", util::fmt_dt(&s.expires_at), util::fmt_left(&s.expires_at))));
        }
        self.out(pairs(&rows));
        Ok(())
    }

    async fn reinstall(
        &mut self,
        query: &str,
        os: &str,
        recipe: Option<&str>,
        keys: &[String],
        password_stdin: bool,
    ) -> Result<()> {
        let s = self.service(query).await?;
        let systems = self.c.operating_systems().await?;
        let os = find_choice(&systems, os, "OS", "`azc os`")?;
        let os_label = systems.iter().find(|c| c.value == os).map_or_else(|| os.clone(), |c| c.label.clone());
        let recipe = match recipe {
            Some(r) => find_choice(&self.c.os_recipes().await?, r, "recipe", "`azc os`")?,
            None => String::new(),
        };
        let mut key_ids = Vec::new();
        if !keys.is_empty() {
            let all = self.c.ssh_keys().await?;
            for k in keys {
                key_ids.push(pick(all.clone(), k, "SSH key", |x| x.id, |x| &x.name)?.id);
            }
        }
        let (password, _) = read_password(self.io, password_stdin)?;
        let name = s.title();
        let details = [format!("New OS: {os_label}"), "All data on the disk will be destroyed.".to_string()];
        self.confirm_name(&format!("Reinstall OS on {name}?"), &details, &name)?;
        self.c.reinstall(s.id, &os, &recipe, &password, &key_ids).await?;
        self.io.note(&format!("{name}: reinstall started, the root password is below"));
        self.print_secret("password", &password)
    }

    async fn renew(&mut self, query: &str, term: Option<&str>, count: u32) -> Result<()> {
        let s = self.service(query).await?;
        let prices = self.c.service_prices(s.id).await?;
        if prices.is_empty() {
            bail!("API gave no price for the renewal, {NO_PRICE}");
        }
        let term = term.map_or_else(|| s.payment_term.clone(), str::to_string);
        let Some(price) = prices.iter().find(|(t, _)| *t == term).map(|(_, p)| *p) else {
            let terms: Vec<&str> = prices.iter().map(|(t, _)| t.as_str()).collect();
            bail!("no price for the term «{term}», choose one with --term: {}", terms.join(", "));
        };
        let cur = self.currency().await;
        let total = util::money(price * f64::from(count), &cur);
        let details = [format!("Term: {count} × {}", util::term_label(&term))];
        self.confirm(&format!("Renew {}? {total} is charged from the balance.", s.title()), &details)?;
        paid(self.c.prolong(s.id, &term, count).await.map_err(money_error)?)?;
        self.line(format!("{}: renewed, {total} charged", s.title()));
        Ok(())
    }

    async fn backup_cmd(&mut self, cmd: BackupCmd) -> Result<()> {
        match cmd {
            BackupCmd::List { service } => {
                let s = self.service(&service).await?;
                let list = self.c.backups(s.id).await?;
                if self.json {
                    let v: Vec<Value> = list
                        .iter()
                        .map(|b| json!({"id": b.id, "name": b.name, "status": b.status, "size": b.size, "createdAt": b.created_at}))
                        .collect();
                    return self.print_json(&json!(v));
                }
                let rows: Vec<[String; 5]> = list
                    .iter()
                    .map(|b| {
                        [
                            b.id.to_string(),
                            b.name.clone(),
                            b.status.clone(),
                            b.size.map(util::bytes).unwrap_or_default(),
                            util::fmt_dt(&b.created_at),
                        ]
                    })
                    .collect();
                self.out(table(["ID", "Name", "Status", "Size", "Created"], &rows));
                Ok(())
            }
            BackupCmd::Create { service, name } => {
                let s = self.service(&service).await?;
                let name = name.unwrap_or_else(|| format!("manual-{}", chrono::Local::now().format("%Y%m%d-%H%M")));
                self.c.create_backup(s.id, &name).await?;
                self.line(format!("{}: backup {name} started", s.title()));
                Ok(())
            }
            BackupCmd::Restore { service, backup } => {
                let s = self.service(&service).await?;
                let b = pick(self.c.backups(s.id).await?, &backup, "backup", |b| b.id, |b| &b.name)?;
                let name = s.title();
                let details =
                    [format!("Backup: {}", b.name), "Current disk data will be replaced by the backup.".into()];
                self.confirm_name(&format!("Restore {name}?"), &details, &name)?;
                self.c.restore_backup(s.id, b.id).await?;
                self.line(format!("{name}: restore from {} started", b.name));
                Ok(())
            }
            BackupCmd::Delete { service, backup } => {
                let s = self.service(&service).await?;
                let b = pick(self.c.backups(s.id).await?, &backup, "backup", |b| b.id, |b| &b.name)?;
                self.confirm(
                    &format!("Delete backup {}?", b.name),
                    &["The backup will be deleted permanently.".into()],
                )?;
                self.c.delete_backup(s.id, b.id).await?;
                self.line(format!("{}: backup {} deleted", s.title(), b.name));
                Ok(())
            }
            BackupCmd::Enable { service } => {
                let s = self.service(&service).await?;
                let Some(price) = self.c.backups_price(s.id).await? else {
                    bail!("API gave no price for backups, {NO_PRICE}");
                };
                let price = util::money(price, &self.currency().await);
                self.confirm(&format!("Enable backups on {}? {price} is charged from the balance.", s.title()), &[])?;
                self.c.set_backups(s.id, true).await.map_err(money_error)?;
                self.line(format!("{}: backups on, {price} charged", s.title()));
                Ok(())
            }
            BackupCmd::Disable { service } => {
                let s = self.service(&service).await?;
                let details = ["Automatic backups stop; existing ones may be removed.".to_string()];
                self.confirm(&format!("Disable backups on {}?", s.title()), &details)?;
                self.c.set_backups(s.id, false).await?;
                self.line(format!("{}: backups off", s.title()));
                Ok(())
            }
            BackupCmd::Schedule { service, set } => self.schedule(&service, set).await,
        }
    }

    async fn schedule(&mut self, query: &str, set: ScheduleArgs) -> Result<()> {
        let s = self.service(query).await?;
        let current = util::backup_schedule(&s.schedule);
        if set.off {
            self.confirm(
                &format!("Remove the backup schedule on {}?", s.title()),
                &["Backups are made only by hand after this.".into()],
            )?;
            self.c.delete_backup_schedule(s.id).await?;
            self.line(format!("{}: backup schedule removed", s.title()));
            return Ok(());
        }
        let Some(every) = set.every else {
            if set.keep.is_some() || set.day.is_some() {
                bail!("add --every day, week or month");
            }
            if self.json {
                return self.print_json(&s.schedule);
            }
            let text = current.map_or_else(|| "no schedule".to_string(), |x| schedule_text(&x));
            self.line(format!("{}: {text}", s.title()));
            return Ok(());
        };
        let keep = set.keep.or(current.as_ref().map(|c| c.limit).filter(|l| (1..=5).contains(l))).unwrap_or(1);
        let mut body = match every {
            Every::Day => json!({ "type": "daily", "limit": keep }),
            Every::Week => json!({ "type": "weekly", "limit": keep }),
            Every::Month => json!({ "type": "monthly", "limit": keep }),
        };
        match (every, set.day.as_deref()) {
            (Every::Week, Some(d)) => {
                body["weekDay"] = json!(week_day(d).ok_or_else(|| anyhow!("--day: a week day, such as monday"))?);
            }
            (Every::Month, Some(d)) => {
                let n = d.trim().parse::<u32>().ok().filter(|n| (1..=30).contains(n));
                body["monthDay"] = json!(n.ok_or_else(|| anyhow!("--day: a month day, 1–30"))?);
            }
            (Every::Week, None) => body["weekDay"] = json!(1),
            (Every::Month, None) => body["monthDay"] = json!(1),
            (Every::Day, Some(_)) => bail!("--day is only for --every week or month"),
            (Every::Day, None) => {}
        }
        let text = util::backup_schedule(&body).map(|x| schedule_text(&x)).unwrap_or_default();
        self.c.set_backup_schedule(s.id, body).await?;
        self.line(format!("{}: backups {text}", s.title()));
        Ok(())
    }

    async fn ip_cmd(&mut self, cmd: IpCmd) -> Result<()> {
        match cmd {
            IpCmd::List { service } => {
                let s = self.service(&service).await?;
                let (v4, v6) = tokio::join!(self.c.ipv4(s.id), self.c.ipv6(s.id));
                let (v4, v6) = (v4?, v6.unwrap_or_default());
                if self.json {
                    let a: Vec<Value> = v4
                        .iter()
                        .map(|i| json!({"ip": i.value, "main": i.value == s.ip, "ptr": i.domain, "gateway": i.gateway, "mask": i.mask}))
                        .collect();
                    let b: Vec<Value> = v6
                        .iter()
                        .map(|i| json!({"network": i.value, "prefix": i.prefix, "gateway": i.gateway, "ips": i.ips}))
                        .collect();
                    return self.print_json(&json!({ "ipv4": a, "ipv6": b }));
                }
                let rows: Vec<[String; 4]> = v4
                    .iter()
                    .map(|i| {
                        let main = if i.value == s.ip { "main" } else { "" };
                        [i.value.clone(), main.to_string(), i.domain.clone(), i.gateway.clone()]
                    })
                    .collect();
                self.out(table(["IPv4", "", "PTR", "Gateway"], &rows));
                for net in &v6 {
                    let prefix = if net.prefix.is_empty() { String::new() } else { format!("/{}", net.prefix) };
                    self.line(format!("IPv6  {}{prefix}", clean(&net.value)));
                }
                Ok(())
            }
            IpCmd::Ptr { service, ip, domain } => {
                let s = self.service(&service).await?;
                let key = self.ip_key(s.id, &ip).await?;
                let domain = domain.trim().trim_end_matches('.').to_string();
                self.c.edit_ptr(s.id, &key, &domain).await?;
                self.line(format!("{ip}: PTR {domain}"));
                Ok(())
            }
            IpCmd::Main { service, ip } => {
                let s = self.service(&service).await?;
                let key = self.ip_key(s.id, &ip).await?;
                let details = ["The server's primary address changes; a reboot may be needed.".to_string()];
                self.confirm(&format!("Make {ip} main on {}?", s.title()), &details)?;
                self.c.make_main_ip(s.id, &key).await?;
                self.line(format!("{}: {ip} is the main address", s.title()));
                Ok(())
            }
        }
    }

    async fn ip_key(&self, id: i64, ip: &str) -> Result<String> {
        self.c
            .ipv4(id)
            .await?
            .into_iter()
            .find(|i| i.value == ip.trim())
            .map(|i| i.key)
            .ok_or_else(|| anyhow!("no IPv4 {ip} on this service, see `azc ip list`"))
    }

    async fn domain_cmd(&mut self, cmd: DomainCmd) -> Result<()> {
        match cmd {
            DomainCmd::List => {
                let list = self.c.domains().await?;
                if self.json {
                    let v: Vec<Value> = list
                        .iter()
                        .map(|d| json!({"id": d.id, "name": d.name, "status": d.status, "createdAt": d.created_at}))
                        .collect();
                    return self.print_json(&json!(v));
                }
                let rows: Vec<[String; 4]> = list
                    .iter()
                    .map(|d| {
                        [d.id.to_string(), d.name.clone(), d.status.replace('_', " "), util::fmt_date(&d.created_at)]
                    })
                    .collect();
                self.out(table(["ID", "Domain", "Status", "Added"], &rows));
                Ok(())
            }
            DomainCmd::Add { name } => {
                let name = name.trim().trim_end_matches('.').to_lowercase();
                let d = self.c.add_domain(&name).await?;
                let ns = self.c.nameservers().await.unwrap_or_default();
                let mut rows = vec![("Domain", d.name.clone())];
                if let Some(t) = &d.verification_token {
                    rows.push(("1. TXT name", format!("_verify.{}", d.name)));
                    rows.push(("1. TXT value", t.clone()));
                }
                if !ns.is_empty() {
                    rows.push(("2. Nameservers", ns.join(", ")));
                }
                self.out(pairs(&rows));
                self.io
                    .note("Add the TXT record at the current DNS host, run `azc domain verify`, then point NS to Aéza");
                Ok(())
            }
            DomainCmd::Delete { domain } => {
                let d = self.domain(&domain).await?;
                let details = ["The zone and all its DNS records are removed.".to_string()];
                self.confirm_name(&format!("Delete domain {}?", d.name), &details, &d.name)?;
                self.c.delete_domain(d.id).await?;
                self.line(format!("{}: deleted", d.name));
                Ok(())
            }
            DomainCmd::Verify { domain } => {
                let d = self.domain(&domain).await?;
                let v = self.c.verify_domain(d.id).await?;
                if v.status == "pending_verification" {
                    bail!("not verified yet: TXT _verify.{} not found", d.name);
                }
                self.line(format!("{}: ownership confirmed", d.name));
                Ok(())
            }
            DomainCmd::Delegation { domain } => {
                let d = self.domain(&domain).await?;
                if !self.c.check_delegation(&d.name).await? {
                    self.c.schedule_ns_check(d.id).await?;
                    bail!("{}: not delegated yet, a new NS check is scheduled", d.name);
                }
                self.line(format!("{}: points to Aéza nameservers", d.name));
                Ok(())
            }
            DomainCmd::Ns { domain, servers } => {
                let s = self.service(&domain).await?;
                let ns: Vec<String> = servers.iter().map(|x| x.trim().trim_end_matches('.').to_lowercase()).collect();
                let details = [ns.join(", "), "DNS changes can take up to 24–48 hours to spread.".to_string()];
                self.confirm(&format!("Change nameservers of {}?", s.title()), &details)?;
                self.c.service_command(s.id, "ns.change", json!({ "ns": ns })).await?;
                self.line(format!("{}: nameservers change sent", s.title()));
                Ok(())
            }
        }
    }

    async fn dns_cmd(&mut self, cmd: DnsCmd) -> Result<()> {
        match cmd {
            DnsCmd::List { domain } => {
                let d = self.domain(&domain).await?;
                let list = self.c.records(d.id).await?;
                if self.json {
                    let v: Vec<Value> = list
                        .iter()
                        .map(|r| {
                            json!({"id": r.id, "type": r.kind, "name": r.name, "content": r.content, "ttl": r.ttl,
                                   "priority": r.priority, "weight": r.weight, "port": r.port,
                                   "enabled": r.is_enabled, "note": r.note})
                        })
                        .collect();
                    return self.print_json(&json!(v));
                }
                let rows: Vec<[String; 6]> = list
                    .iter()
                    .map(|r| {
                        let content = match r.priority {
                            Some(p) => format!("{p} {}", r.content),
                            None => r.content.clone(),
                        };
                        let on = if r.is_enabled { "on" } else { "off" };
                        [r.id.to_string(), r.kind.clone(), r.name.clone(), r.ttl.to_string(), on.to_string(), content]
                    })
                    .collect();
                self.out(table(["ID", "Type", "Name", "TTL", "State", "Content"], &rows));
                Ok(())
            }
            DnsCmd::Add { domain, kind, name, content, opts, disabled } => {
                let d = self.domain(&domain).await?;
                let kind = kind.to_uppercase();
                let body = record_body(&kind, &name, &content, !disabled, &opts, None);
                self.c.create_record(d.id, body).await?;
                self.line(format!("{}: {kind} {name} added", d.name));
                Ok(())
            }
            DnsCmd::Set { domain, record, name, content, opts, enable, disable } => {
                let d = self.domain(&domain).await?;
                let old = pick(self.c.records(d.id).await?, &record.to_string(), "DNS record", |r| r.id, |_| "")?;
                let enabled = if enable {
                    true
                } else if disable {
                    false
                } else {
                    old.is_enabled
                };
                let name = name.unwrap_or_else(|| old.name.clone());
                let content = content.unwrap_or_else(|| old.content.clone());
                let body = record_body(&old.kind, &name, &content, enabled, &opts, Some(&old));
                self.c.update_record(d.id, record, body).await?;
                self.line(format!("{}: record {record} updated", d.name));
                Ok(())
            }
            DnsCmd::Delete { domain, record } => {
                let d = self.domain(&domain).await?;
                let r = pick(self.c.records(d.id).await?, &record.to_string(), "DNS record", |r| r.id, |_| "")?;
                let what = format!("{} {} {}", r.kind, r.name, r.content);
                self.confirm(&format!("Delete DNS record {}?", clean(&what)), &[])?;
                self.c.delete_record(d.id, record).await?;
                self.line(format!("{}: record {record} deleted", d.name));
                Ok(())
            }
        }
    }

    async fn ssh_key_cmd(&mut self, cmd: SshKeyCmd) -> Result<()> {
        match cmd {
            SshKeyCmd::List => {
                let list = self.c.ssh_keys().await?;
                if self.json {
                    let v: Vec<Value> = list
                        .iter()
                        .map(|k| json!({"id": k.id, "name": k.name, "publicKey": k.public_key, "auto": k.auto_assign, "createdAt": k.created_at}))
                        .collect();
                    return self.print_json(&json!(v));
                }
                let rows: Vec<[String; 4]> = list
                    .iter()
                    .map(|k| {
                        let auto = if k.auto_assign { "auto" } else { "" };
                        [k.id.to_string(), k.name.clone(), auto.to_string(), util::trunc(&k.public_key, 40)]
                    })
                    .collect();
                self.out(table(["ID", "Name", "", "Key"], &rows));
                Ok(())
            }
            SshKeyCmd::Add { name, file, auto } => {
                let key = if file == Path::new("-") {
                    self.io.stdin()?
                } else {
                    std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?
                };
                let key = key.trim();
                if key.is_empty() || key.contains("PRIVATE KEY") {
                    bail!("this is not a public key: use the .pub file");
                }
                self.c.create_ssh_key(&name, key, auto).await?;
                self.line(format!("SSH key {name} added"));
                Ok(())
            }
            SshKeyCmd::Delete { key } => {
                let k = pick(self.c.ssh_keys().await?, &key, "SSH key", |k| k.id, |k| &k.name)?;
                self.confirm(
                    &format!("Delete SSH key {}?", k.name),
                    &["Servers that already have it keep it.".into()],
                )?;
                self.c.delete_ssh_key(k.id).await?;
                self.line(format!("SSH key {} deleted", k.name));
                Ok(())
            }
        }
    }

    async fn os(&mut self) -> Result<()> {
        let (os, recipes) = tokio::join!(self.c.operating_systems(), self.c.os_recipes());
        let (os, recipes) = (os?, recipes.unwrap_or_default());
        if self.json {
            let pair = |list: &[Choice]| -> Vec<Value> {
                list.iter().map(|c| json!({"value": c.value, "name": c.label})).collect()
            };
            return self.print_json(&json!({ "os": pair(&os), "recipes": pair(&recipes) }));
        }
        let rows =
            |list: &[Choice]| -> Vec<[String; 2]> { list.iter().map(|c| [c.value.clone(), c.label.clone()]).collect() };
        self.out(table(["OS", "Name"], &rows(&os)));
        if !recipes.is_empty() {
            self.line("");
            self.out(table(["Recipe", "Name"], &rows(&recipes)));
        }
        Ok(())
    }

    async fn balance(&mut self) -> Result<()> {
        let a = self.c.account().await?;
        let cur = a.currency_code().to_string();
        if self.json {
            return self.print_json(&json!({
                "balance": a.balance, "bonus": a.bonus_balance, "referral": a.withdraw_balance, "currency": cur
            }));
        }
        let mut rows = vec![("Balance", util::money(a.balance, &cur))];
        if a.bonus_balance > 0.0 {
            rows.push(("Bonuses", util::money(a.bonus_balance, &cur)));
        }
        if a.withdraw_balance > 0.0 {
            rows.push(("Referral", util::money(a.withdraw_balance, &cur)));
        }
        self.out(pairs(&rows));
        Ok(())
    }

    async fn transactions(&mut self, limit: usize) -> Result<()> {
        let (list, cur) = tokio::join!(self.c.transactions(), self.currency());
        let list: Vec<_> = list?.into_iter().take(limit).collect();
        if self.json {
            let v: Vec<Value> = list
                .iter()
                .map(|t| {
                    json!({"id": t.id, "type": t.kind, "amount": t.amount, "bonus": t.bonus_amount, "status": t.status,
                           "serviceId": t.service_id, "createdAt": t.created_at, "performedAt": t.performed_at})
                })
                .collect();
            return self.print_json(&json!(v));
        }
        let rows: Vec<[String; 5]> = list
            .iter()
            .map(|t| {
                let date = if t.performed_at.is_empty() { &t.created_at } else { &t.performed_at };
                let sign = if t.amount < 0.0 { "-" } else { "" };
                [
                    util::fmt_dt(date),
                    util::transaction_type(&t.kind).to_string(),
                    format!("{sign}{}", util::money(t.amount, &cur)),
                    t.status.clone(),
                    t.service_id.map(|i| i.to_string()).unwrap_or_default(),
                ]
            })
            .collect();
        self.out(table(["Date", "Type", "Amount", "Status", "Service"], &rows));
        Ok(())
    }
}

pub fn services_json(list: &[Service]) -> Value {
    list.iter()
        .map(|s| {
            json!({
                "id": s.id, "name": s.name, "status": s.status, "ip": s.ip,
                "type": s.type_slug, "product": s.product_title(), "location": s.location_code,
                "price": s.price, "paymentTerm": s.payment_term, "expiresAt": s.expires_at,
                "autoProlong": s.auto_prolong,
            })
        })
        .collect()
}

pub fn services_table(list: &[Service]) -> String {
    let rows: Vec<[String; 6]> = list
        .iter()
        .map(|s| {
            [
                s.id.to_string(),
                s.name.clone(),
                util::service_status(&s.status).0.to_string(),
                s.ip.clone(),
                s.product_title(),
                util::fmt_date(&s.expires_at),
            ]
        })
        .collect();
    table(["ID", "Name", "Status", "IP", "Plan", "Paid until"], &rows)
}
