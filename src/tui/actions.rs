use std::time::{Duration, Instant};

use serde_json::json;

use super::{
    app::{
        App, CLIPBOARD_SECS, Confirm, DetailKind, Focus, Info, InfoRow, Item, Level, Menu, Msg, Overlay, PaletteState,
        Section, Source, Wait,
    },
    forms::{Field, Form, gen_password},
    pay::{self, PayAction, PayForm, PayOp},
    theme::Theme,
};
use crate::{
    api::{
        Client,
        models::{Choice, DnsRecord, Domain, Ipv4, Service},
    },
    clipboard,
    config::Site,
    util::{self, money, term_label},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctl {
    Restart,
    Stop,
    Start,
}

#[derive(Debug, Clone)]
pub enum Action {
    Ctl { id: i64, kind: Ctl, force: bool },
    Reinstall(i64),
    ChangePassword(i64),
    Rescue { id: i64, enter: bool },
    Vnc(i64),
    CreateBackup(i64),
    BackupMenu { id: i64, backup: i64, name: String },
    IpMenu { id: i64, key: String },
    RenewExpiring,
    EditAccountName,
    ChangeAccountPassword,
    CopyReferral,
    Pay(PayAction),
    ChangeNs(i64),
    RegenLicenseKey(i64),
    ChangeLicenseIp(i64),
    ActivateBonus(i64),
    PromoCode,
    PanelLink(i64),
    SetBackups { id: i64, on: bool },
    BackupSchedule(i64),
    DeleteBackupSchedule(i64),
    EditPtr { id: i64, key: String },
    MakeMainIp { id: i64, key: String },
    RestoreBackup { id: i64, backup: i64, name: String },
    DeleteBackup { id: i64, backup: i64, name: String },
    Rename(i64),
    AutoProlong { id: i64, on: bool },
    Prolong(i64),
    DeleteService(i64),
    ServiceMenu(i64),
    Copy(String),
    CopySecret(String),
    ToggleActions,
    AddRecord(i64),
    RecordMenu { domain: i64, record: i64 },
    EditRecord { domain: i64, record: i64 },
    ToggleRecord { domain: i64, record: i64, on: bool },
    DeleteRecord { domain: i64, record: i64 },
    AddSshKey,
    EditSshKey(i64),
    DeleteSshKey(i64),
    CloseSession(i64),
    CloseOtherSessions,
    NewApiKey,
    EditApiKeyItem(i64),
    ApiKeyActive { id: i64, on: bool },
    DeleteApiKey(i64),
    AddDomain,
    DeleteDomain(i64),
    VerifyDomain(i64),
    CheckDelegation(i64),
    TicketReply(i64),
    TicketSolve(i64),
    NewTicket(Option<i64>),
    RateTicket(i64),
    React { ticket: i64, message: i64, reaction: &'static str },
    NotificationsReadAll,
    Goto(Section),
    OpenService(i64),
    SetTheme(Theme),
    ToggleStreamer,
    CycleKeys,
    CheckUpdate,
    SwitchProfile(String),
    AddProfile,
    EditApiKey,
    EditSite,
    CycleRefresh,
    Refresh,
    Help,
    Log,
    Quit,
}

#[derive(Debug, Clone)]
pub enum Op {
    Ctl {
        id: i64,
        kind: Ctl,
        force: bool,
    },
    Reinstall {
        id: i64,
        os: String,
        recipe: String,
        password: String,
        keys: Vec<i64>,
    },
    ChangePassword {
        id: i64,
        password: String,
    },
    Rescue {
        id: i64,
        enter: bool,
    },
    Vnc(i64),
    CreateBackup {
        id: i64,
        name: String,
    },
    RestoreBackup {
        id: i64,
        backup: i64,
    },
    DeleteBackup {
        id: i64,
        backup: i64,
    },
    EditService {
        id: i64,
        name: Option<String>,
        auto_prolong: Option<bool>,
    },
    Prolong {
        id: i64,
        term: String,
        count: u32,
    },
    DeleteService(i64),
    CreateRecord {
        domain: i64,
        body: serde_json::Value,
    },
    UpdateRecord {
        domain: i64,
        record: i64,
        body: serde_json::Value,
    },
    DeleteRecord {
        domain: i64,
        record: i64,
    },
    CreateSshKey {
        name: String,
        key: String,
        auto: bool,
    },
    DeleteSshKey(i64),
    TicketReply {
        id: i64,
        body: String,
        files: Vec<std::path::PathBuf>,
    },
    React {
        ticket: i64,
        message: i64,
        reaction: &'static str,
    },
    TicketSolve(i64),
    CreateTicket {
        name: String,
        body: String,
        service: Option<i64>,
        category: Option<i64>,
        files: Vec<std::path::PathBuf>,
    },
    RateTicket {
        id: i64,
        value: i64,
        comment: String,
    },
    NotificationsReadAll,
    NotificationRead(i64),
    EditSshKey {
        id: i64,
        name: String,
        key: String,
        auto: bool,
    },
    CloseSession(i64),
    CloseOtherSessions,
    CreateApiKey {
        name: String,
        ips: Vec<String>,
    },
    AddDomain(String),
    DeleteDomain(i64),
    VerifyDomain(i64),
    CheckDelegation {
        id: i64,
        name: String,
    },
    EditPtr {
        id: i64,
        key: String,
        domain: String,
    },
    BulkProlong(Vec<(i64, String)>),
    AccountName(String),
    AccountPassword {
        current: String,
        new: String,
    },
    Command {
        id: i64,
        command: &'static str,
        body: serde_json::Value,
        label: &'static str,
    },
    ActivateBonus(i64),
    PromoCode(String),
    PanelLink(i64),
    SetBackups {
        id: i64,
        on: bool,
    },
    BackupSchedule {
        id: i64,
        body: serde_json::Value,
    },
    DeleteBackupSchedule(i64),
    MakeMainIp {
        id: i64,
        key: String,
    },
    EditApiKey {
        id: i64,
        body: serde_json::Value,
    },
    DeleteApiKey(i64),
    Pay(PayOp),
}

pub enum OpOut {
    Done,
    Info(Info),
    Warn(String),
}

#[derive(Debug, Clone, Copy)]
pub enum After {
    Service(i64),
    ServiceGone(i64),
    Domain(i64),
    Ticket(i64),
    Renewed,
    Paid(Option<i64>),
    Withdrawn,
    Bonuses,
    List(Source),
    Gone(DetailKind, Source),
}

#[derive(Debug, Clone)]
pub enum FormKind {
    ApiKey,
    Reinstall { id: i64, name: String },
    ChangePassword(i64),
    CreateBackup(i64),
    Rename(i64),
    Prolong { id: i64, prices: Vec<(String, f64)> },
    Record { domain: i64, record: Option<i64> },
    SshKey(Option<i64>),
    ApiKeyItem(Option<i64>),
    AddDomain,
    Ptr { id: i64, key: String },
    BackupSchedule(i64),
    PromoCode,
    AccountName,
    AccountPassword,
    ChangeNs(i64),
    LicenseIp(i64),
    Pay(PayForm),
    TicketReply(i64),
    NewTicket(Option<i64>),
    RateTicket(i64),
}

impl Op {
    pub const fn moves_money(&self) -> bool {
        match self {
            Self::Prolong { .. } | Self::BulkProlong(_) | Self::SetBackups { on: true, .. } => true,
            Self::Pay(p) => p.moves_money(),
            _ => false,
        }
    }

    fn label(&self) -> String {
        let s = match self {
            Self::Ctl { kind: Ctl::Restart, .. } => "Restart",
            Self::Ctl { kind: Ctl::Stop, .. } => "Power off",
            Self::Ctl { kind: Ctl::Start, .. } => "Power on",
            Self::Reinstall { .. } => "OS reinstall",
            Self::ChangePassword { .. } => "Password change",
            Self::Rescue { enter: true, .. } => "Enter rescue",
            Self::Rescue { enter: false, .. } => "Leave rescue",
            Self::Vnc(_) => "VNC",
            Self::CreateBackup { .. } => "Backup creation",
            Self::RestoreBackup { .. } => "Backup restore",
            Self::DeleteBackup { .. } => "Backup deletion",
            Self::EditService { name: Some(_), .. } => "Rename",
            Self::EditService { .. } => "Auto-renewal",
            Self::Prolong { .. } => "Renewal",
            Self::DeleteService(_) => "Service deletion",
            Self::CreateRecord { .. } => "New DNS record",
            Self::UpdateRecord { .. } => "DNS record update",
            Self::DeleteRecord { .. } => "DNS record deletion",
            Self::CreateSshKey { .. } => "SSH key upload",
            Self::DeleteSshKey(_) => "SSH key deletion",
            Self::TicketReply { .. } => "Ticket reply",
            Self::TicketSolve(_) => "Ticket resolve",
            Self::CreateTicket { .. } => "New ticket",
            Self::RateTicket { .. } => "Ticket rating",
            Self::React { .. } => "Reaction",
            Self::NotificationsReadAll | Self::NotificationRead(_) => "Notifications",
            Self::EditSshKey { .. } => "SSH key update",
            Self::CloseSession(_) => "Session close",
            Self::CloseOtherSessions => "Closing other sessions",
            Self::CreateApiKey { .. } => "New API key",
            Self::EditApiKey { .. } => "API key update",
            Self::DeleteApiKey(_) => "API key deletion",
            Self::AddDomain(_) => "Domain add",
            Self::DeleteDomain(_) => "Domain deletion",
            Self::VerifyDomain(_) => "Ownership check",
            Self::CheckDelegation { .. } => "Delegation check",
            Self::EditPtr { .. } => "PTR update",
            Self::BulkProlong(_) => "Bulk renewal",
            Self::AccountName(_) => "Display name",
            Self::AccountPassword { .. } => "Account password",
            Self::Command { label, .. } => label,
            Self::ActivateBonus(_) => "Bonus activation",
            Self::PromoCode(_) => "Promo code",
            Self::PanelLink(_) => "Panel link",
            Self::SetBackups { on: true, .. } => "Backups on",
            Self::SetBackups { on: false, .. } => "Backups off",
            Self::BackupSchedule { .. } => "Backup schedule",
            Self::DeleteBackupSchedule(_) => "Backup schedule removal",
            Self::MakeMainIp { .. } => "Main IP change",
            Self::Pay(p) => p.label(),
        };
        s.to_string()
    }

    const fn after(&self) -> After {
        match self {
            Self::Ctl { id, .. }
            | Self::Reinstall { id, .. }
            | Self::ChangePassword { id, .. }
            | Self::Rescue { id, .. }
            | Self::Vnc(id)
            | Self::CreateBackup { id, .. }
            | Self::RestoreBackup { id, .. }
            | Self::DeleteBackup { id, .. }
            | Self::EditService { id, .. }
            | Self::Prolong { id, .. }
            | Self::EditPtr { id, .. }
            | Self::PanelLink(id)
            | Self::Command { id, .. }
            | Self::SetBackups { id, .. }
            | Self::BackupSchedule { id, .. }
            | Self::DeleteBackupSchedule(id)
            | Self::MakeMainIp { id, .. } => After::Service(*id),
            Self::DeleteService(id) => After::ServiceGone(*id),
            Self::BulkProlong(_) => After::Renewed,
            Self::Pay(p) => p.after(),
            Self::ActivateBonus(_) | Self::PromoCode(_) => After::Bonuses,
            Self::AccountName(_) | Self::AccountPassword { .. } => After::List(Source::Account),
            Self::CreateRecord { domain, .. }
            | Self::UpdateRecord { domain, .. }
            | Self::DeleteRecord { domain, .. } => After::Domain(*domain),
            Self::CreateSshKey { .. } | Self::EditSshKey { .. } => After::List(Source::SshKeys),
            Self::DeleteSshKey(id) => After::Gone(DetailKind::SshKey(*id), Source::SshKeys),
            Self::TicketReply { id, .. }
            | Self::TicketSolve(id)
            | Self::RateTicket { id, .. }
            | Self::React { ticket: id, .. } => After::Ticket(*id),
            Self::CreateTicket { .. } => After::List(Source::Tickets),
            Self::NotificationsReadAll | Self::NotificationRead(_) => After::List(Source::Notifications),
            Self::CloseSession(id) => After::Gone(DetailKind::Session(*id), Source::Sessions),
            Self::CloseOtherSessions => After::List(Source::Sessions),
            Self::CreateApiKey { .. } | Self::EditApiKey { .. } => After::List(Source::ApiKeys),
            Self::DeleteApiKey(id) => After::Gone(DetailKind::ApiKey(*id), Source::ApiKeys),
            Self::AddDomain(_) | Self::VerifyDomain(_) | Self::CheckDelegation { .. } => After::List(Source::Domains),
            Self::DeleteDomain(id) => After::Gone(DetailKind::Domain(*id), Source::Domains),
        }
    }

    async fn run(self, c: Client) -> crate::api::Result<OpOut> {
        match self {
            Self::Ctl { id, kind, force } => {
                let action = match kind {
                    Ctl::Restart => "restart",
                    Ctl::Stop => "suspend",
                    Ctl::Start => "resume",
                };
                c.ctl(id, action, force).await?;
            }
            Self::Reinstall { id, os, recipe, password, keys } => {
                c.reinstall(id, &os, &recipe, &password, &keys).await?;
                return Ok(OpOut::Info(
                    Info::new("Reinstall started", vec![InfoRow::secret("Root password", password)])
                        .note("Save the password: y — copy"),
                ));
            }
            Self::ChangePassword { id, password } => {
                c.change_password(id, &password).await?;
                return Ok(OpOut::Info(
                    Info::new("Password changed", vec![InfoRow::secret("New password", password)]).note("y — copy"),
                ));
            }
            Self::Rescue { id, enter } => c.rescue(id, enter).await?,
            Self::Vnc(id) => {
                let v = c.vnc(id).await?;
                return Ok(OpOut::Info(
                    Info::new("VNC", vec![InfoRow::new("Address", v.address), InfoRow::secret("Password", v.password)])
                        .note("y / Enter — copy the row"),
                ));
            }
            Self::CreateBackup { id, name } => c.create_backup(id, &name).await?,
            Self::RestoreBackup { id, backup } => c.restore_backup(id, backup).await?,
            Self::DeleteBackup { id, backup } => c.delete_backup(id, backup).await?,
            Self::EditService { id, name, auto_prolong } => c.edit_service(id, name.as_deref(), auto_prolong).await?,
            Self::Prolong { id, term, count } => return Ok(paid(c.prolong(id, &term, count).await?)),
            Self::BulkProlong(items) => return Ok(paid(c.prolong_bulk(&items).await?)),
            Self::ActivateBonus(id) => c.activate_bonus(id).await?,
            Self::AccountName(name) => c.set_profile_name(&name).await?,
            Self::AccountPassword { current, new } => {
                c.change_account_password(&current, &new).await?;
                return Ok(OpOut::Info(
                    Info::new("Account password changed", vec![InfoRow::secret("New password", new)])
                        .note("Sign in to the website with it from now on: y — copy"),
                ));
            }
            Self::Command { id, command, body, .. } => c.service_command(id, command, body).await?,
            Self::PromoCode(code) => {
                let rows = match c.use_promo(&code).await? {
                    Some(b) => vec![
                        InfoRow::new("Bonus", util::bonus_title(&b.type_slug)),
                        InfoRow::new("What", util::bonus_text(&b, "")),
                        InfoRow::new("Status", util::bonus_state(&b).0),
                    ],
                    None => vec![InfoRow::new("Code", code)],
                };
                return Ok(OpOut::Info(Info::new("Promo code accepted", rows).note("See ACCOUNT → Bonuses")));
            }
            Self::PanelLink(id) => {
                let link = c.panel_link(id).await?;
                return Ok(OpOut::Info(
                    Info::new("Control panel", vec![InfoRow::secret("Link", link)])
                        .note("The link may sign you in: y — copy, do not share"),
                ));
            }
            Self::DeleteService(id) => c.delete_service(id).await?,
            Self::CreateRecord { domain, body } => c.create_record(domain, body).await?,
            Self::UpdateRecord { domain, record, body } => c.update_record(domain, record, body).await?,
            Self::DeleteRecord { domain, record } => c.delete_record(domain, record).await?,
            Self::CreateSshKey { name, key, auto } => c.create_ssh_key(&name, &key, auto).await?,
            Self::DeleteSshKey(id) => c.delete_ssh_key(id).await?,
            Self::TicketReply { id, body, files } => {
                let ids = upload_all(&c, &files).await?;
                c.ticket_reply(id, &body, &ids).await?;
            }
            Self::React { ticket, message, reaction } => c.react(ticket, message, reaction).await?,
            Self::TicketSolve(id) => c.ticket_solve(id).await?,
            Self::CreateTicket { name, body, service, category, files } => {
                let ids = upload_all(&c, &files).await?;
                c.create_ticket(&name, &body, service, category, &ids).await?;
            }
            Self::RateTicket { id, value, comment } => c.rate_ticket(id, value, &comment).await?,
            Self::NotificationsReadAll => c.notifications_read_all().await?,
            Self::NotificationRead(id) => c.notification_read(id).await?,
            Self::EditSshKey { id, name, key, auto } => c.edit_ssh_key(id, &name, &key, auto).await?,
            Self::CloseSession(id) => c.close_session(id).await?,
            Self::CloseOtherSessions => c.close_other_sessions().await?,
            Self::CreateApiKey { name, ips } => {
                let k = c.create_api_key(&name, &ips).await?;
                return Ok(OpOut::Info(
                    Info::new(format!("API key {}", k.name), vec![InfoRow::secret("Token", k.token)])
                        .note("Shown only once: y — copy"),
                ));
            }
            Self::EditApiKey { id, body } => c.edit_api_key(id, body).await?,
            Self::DeleteApiKey(id) => c.delete_api_key(id).await?,
            Self::AddDomain(name) => {
                let d = c.add_domain(&name).await?;
                let ns = c.nameservers().await.unwrap_or_default();
                return Ok(OpOut::Info(domain_steps(&d, &ns)));
            }
            Self::DeleteDomain(id) => c.delete_domain(id).await?,
            Self::EditPtr { id, key, domain } => c.edit_ptr(id, &key, &domain).await?,
            Self::SetBackups { id, on } => c.set_backups(id, on).await?,
            Self::BackupSchedule { id, body } => c.set_backup_schedule(id, body).await?,
            Self::DeleteBackupSchedule(id) => c.delete_backup_schedule(id).await?,
            Self::Pay(p) => return p.run(c).await,
            Self::MakeMainIp { id, key } => c.make_main_ip(id, &key).await?,
            Self::VerifyDomain(id) => {
                let d = c.verify_domain(id).await?;
                if d.status == "pending_verification" {
                    return Ok(OpOut::Warn(format!("not verified yet: TXT _verify.{} not found", d.name)));
                }
            }
            Self::CheckDelegation { id, name } => {
                if !c.check_delegation(&name).await? {
                    c.schedule_ns_check(id).await?;
                    return Ok(OpOut::Warn("not delegated yet, a new NS check is scheduled".into()));
                }
            }
        }
        Ok(OpOut::Done)
    }
}

pub fn run_op(app: &mut App, op: Op) {
    if app.client.is_none() {
        app.log(Level::Warn, "No API key");
        return;
    }
    let label = op.label();
    let after = op.after();
    let money = op.moves_money();
    app.log(Level::Info, format!("{label}… sent"));
    app.spawn(move |c| async move {
        let result = op.run(c).await.map_err(|e| {
            if money && e.is_uncertain() {
                format!("{e}; it may have gone through: check Billing before you repeat")
            } else {
                e.to_string()
            }
        });
        Msg::OpDone { label, result, after }
    });
}

pub fn op_done(app: &mut App, label: String, result: Result<OpOut, String>, after: After) {
    match result {
        Ok(OpOut::Warn(text)) => app.log(Level::Warn, format!("{label}: {text}")),
        Ok(out) => {
            app.log(Level::Ok, format!("{label}: done"));
            if let OpOut::Info(info) = out {
                if let Some(id) = info.invoice {
                    pay::watch_invoice(app, id);
                }
                if app.overlay.is_none() {
                    app.overlay = Some(Overlay::Info(info));
                } else {
                    app.pending_info = Some(info);
                }
            }
        }
        Err(err) => {
            app.log(Level::Error, format!("{label}: {err}"));
            if matches!(after, After::Paid(_) | After::Renewed | After::Withdrawn) {
                app.fetch(Source::Services);
                app.fetch(Source::Account);
                app.fetch(Source::Transactions);
            }
            return;
        }
    }
    match after {
        After::Service(id) => {
            app.fast_until = Some(Instant::now() + Duration::from_secs(120));
            app.fetch(Source::Services);
            reload_service(app, id);
        }
        After::Paid(service) => pay::after_paid(app, service),
        After::Withdrawn => {
            app.fetch(Source::Referral);
            app.fetch(Source::Account);
        }
        After::ServiceGone(id) => {
            if app.detail.as_ref().is_some_and(|d| d.kind == DetailKind::Service(id)) {
                app.close_detail();
            }
            app.fast_until = Some(Instant::now() + Duration::from_secs(120));
            app.fetch(Source::Services);
            app.fetch(Source::Account);
        }
        After::Domain(id) => app.reload_detail(DetailKind::Domain(id), true),
        After::Ticket(id) => {
            app.reload_detail(DetailKind::Ticket(id), true);
            app.fetch(Source::Tickets);
        }
        After::Bonuses => {
            app.fetch(Source::Bonuses);
            app.fetch(Source::Account);
        }
        After::Renewed => {
            app.fetch(Source::Services);
            app.fetch(Source::Expiring);
            app.fetch(Source::Account);
        }
        After::List(src) => app.fetch(src),
        After::Gone(kind, src) => {
            if app.detail.as_ref().is_some_and(|d| d.kind == kind) {
                app.close_detail();
            }
            app.fetch(src);
        }
    }
}

pub fn reload_service(app: &mut App, id: i64) {
    if app.detail.as_ref().is_some_and(|d| d.kind == DetailKind::Service(id)) {
        app.reload_detail(DetailKind::Service(id), true);
    }
}

fn confirm(app: &mut App, title: String, lines: Vec<String>, danger: bool, typed: Option<String>, op: Op) {
    app.overlay = Some(Overlay::Confirm(Confirm { title, lines, danger, typed, input: String::new(), op: Some(op) }));
}

fn form(app: &mut App, f: Form<FormKind>) {
    app.overlay = Some(Overlay::Form(f));
}

pub fn service_actions(s: &Service) -> Vec<(String, Action, bool)> {
    let has = |c: &str| s.can(c);
    let id = s.id;
    let mut v: Vec<(String, Action, bool)> = Vec::new();
    if has("ctl") || has("ctl.restart") {
        v.push(("Restart".into(), Action::Ctl { id, kind: Ctl::Restart, force: false }, false));
    }
    if has("ctl") {
        v.push(("Power on".into(), Action::Ctl { id, kind: Ctl::Start, force: false }, false));
        v.push(("Power off".into(), Action::Ctl { id, kind: Ctl::Stop, force: false }, false));
    }
    if has("ctl.force_off") {
        v.push(("Hard reset".into(), Action::Ctl { id, kind: Ctl::Restart, force: true }, true));
        v.push(("Force power off".into(), Action::Ctl { id, kind: Ctl::Stop, force: true }, true));
    }
    if has("remote.vnc") || has("remote") {
        v.push(("VNC access".into(), Action::Vnc(id), false));
    }
    if has("rescue") {
        if s.status == "rescue" {
            v.push(("Leave rescue".into(), Action::Rescue { id, enter: false }, false));
        } else {
            v.push(("Rescue mode".into(), Action::Rescue { id, enter: true }, false));
        }
    }
    if has("change_password") {
        v.push(("Change password".into(), Action::ChangePassword(id), false));
    }
    if has("backups") {
        match s.backups {
            Some(false) => v.push(("Enable backups".into(), Action::SetBackups { id, on: true }, false)),
            _ => {
                v.push(("Create backup".into(), Action::CreateBackup(id), false));
                v.push(("Backup schedule".into(), Action::BackupSchedule(id), false));
                if util::backup_schedule(&s.schedule).is_some() {
                    v.push(("Remove backup schedule".into(), Action::DeleteBackupSchedule(id), false));
                }
                if s.backups == Some(true) {
                    v.push(("Disable backups".into(), Action::SetBackups { id, on: false }, true));
                }
            }
        }
    }
    if has("reinstall") {
        v.push(("Reinstall OS".into(), Action::Reinstall(id), true));
    }
    v.push(("Rename".into(), Action::Rename(id), false));
    let auto = if s.auto_prolong { "Auto-renew: off" } else { "Auto-renew: on" };
    v.push((auto.into(), Action::AutoProlong { id, on: !s.auto_prolong }, false));
    v.push(("Renew".into(), Action::Prolong(id), false));
    v.extend(pay::service_actions(s));
    if !s.ip.is_empty() {
        v.push(("Copy IP".into(), Action::Copy(s.ip.clone()), false));
    }
    match s.kind() {
        util::DOMAIN => v.push(("Change nameservers".into(), Action::ChangeNs(id), false)),
        "license" => {
            v.push(("Change license IP".into(), Action::ChangeLicenseIp(id), false));
            v.push(("New license key".into(), Action::RegenLicenseKey(id), true));
        }
        _ => {}
    }
    if has("goto") {
        v.push(("Control panel link".into(), Action::PanelLink(id), false));
    }
    v.push(("Ticket about it".into(), Action::NewTicket(Some(id)), false));
    if has("manual_delete") {
        v.push(("Delete service".into(), Action::DeleteService(id), true));
    }
    v
}

pub fn trigger(app: &mut App, action: Action) {
    match action {
        Action::Ctl { id, kind, force } => {
            let name = app.service_name(id);
            let op = Op::Ctl { id, kind, force };
            if kind == Ctl::Start && !force {
                run_op(app, op);
                return;
            }
            let (title, line) = match (kind, force) {
                (Ctl::Restart, false) => ("Restart?", "The server will reboot."),
                (Ctl::Restart, true) => ("Hard reset?", "Like pressing reset: unsaved data is lost."),
                (Ctl::Stop, false) => ("Power off?", "The server will power off."),
                (Ctl::Stop, true) => ("Force power off?", "Like pulling the plug: unsaved data is lost."),
                (Ctl::Start, _) => ("Power on?", ""),
            };
            confirm(app, format!("{title} {name}"), vec![line.into()], force, None, op);
        }
        Action::Reinstall(id) => {
            app.overlay = Some(Overlay::Loading("Loading OS list…".into(), Wait::Reinstall(id)));
            app.spawn(move |c| async move {
                let r = async {
                    let os = c.operating_systems().await?;
                    let recipes = c.os_recipes().await.unwrap_or_default();
                    Ok::<_, crate::api::ApiError>((os, recipes))
                }
                .await;
                Msg::ReinstallData(id, r.map_err(|e| e.to_string()))
            });
        }
        Action::ChangePassword(id) => form(
            app,
            Form::new(
                format!("Change password — {}", app.service_name(id)),
                FormKind::ChangePassword(id),
                vec![
                    Field::secret("password", "New password", gen_password(16))
                        .req()
                        .len(8, 32)
                        .hint("Ctrl+G — generate, Ctrl+R — reveal"),
                ],
            ),
        ),
        Action::Rescue { id, enter } => {
            let name = app.service_name(id);
            let (title, line) = if enter {
                ("Boot into rescue mode?", "The server will reboot into the rescue system.")
            } else {
                ("Leave rescue mode?", "The server will boot from its disk.")
            };
            confirm(app, format!("{title} {name}"), vec![line.into()], false, None, Op::Rescue { id, enter });
        }
        Action::Vnc(id) => run_op(app, Op::Vnc(id)),
        Action::CreateBackup(id) => {
            let name = format!("manual-{}", chrono::Local::now().format("%Y%m%d-%H%M"));
            form(
                app,
                Form::new(
                    format!("New backup — {}", app.service_name(id)),
                    FormKind::CreateBackup(id),
                    vec![Field::text("name", "Name", name).req()],
                )
                .submit_label("Create"),
            );
        }
        Action::SetBackups { id, on: true } => {
            app.overlay = Some(Overlay::Loading("Loading backup price…".into(), Wait::BackupsPrice(id)));
            app.spawn(
                move |c| async move { Msg::BackupsPrice(id, c.backups_price(id).await.map_err(|e| e.to_string())) },
            );
        }
        Action::SetBackups { id, on: false } => {
            let name = app.service_name(id);
            let lines = vec!["Automatic backups stop; existing ones may be removed.".into()];
            confirm(app, format!("Disable backups on {name}?"), lines, true, None, Op::SetBackups { id, on: false });
        }
        Action::BackupSchedule(id) => {
            let cur = app.service_view(id).and_then(|s| util::backup_schedule(&s.schedule)).unwrap_or_default();
            let kinds: Vec<Choice> = util::SCHEDULE_KINDS.iter().map(|(k, l)| Choice::new(*k, *l)).collect();
            let kind_idx = util::SCHEDULE_KINDS.iter().position(|(k, _)| *k == cur.kind).unwrap_or(0);
            let days: Vec<Choice> =
                util::WEEK_DAYS.iter().enumerate().map(|(i, d)| Choice::new((i + 1).to_string(), *d)).collect();
            let f = Form::new(
                format!("Backup schedule — {}", app.service_name(id)),
                FormKind::BackupSchedule(id),
                vec![
                    Field::select("type", "Every", kinds, kind_idx),
                    Field::number("limit", "Keep last", cur.limit.max(1).to_string()).req().hint("1–5 backups"),
                    Field::select("week", "Week day (weekly)", days, cur.week_day.saturating_sub(1) as usize),
                    Field::number("month", "Month day (monthly)", cur.month_day.max(1).to_string()).hint("1–30"),
                ],
            )
            .submit_label("Save");
            form(app, f);
        }
        Action::DeleteBackupSchedule(id) => {
            let name = app.service_name(id);
            let lines = vec!["Backups are made only by hand after this.".into()];
            confirm(
                app,
                format!("Remove backup schedule on {name}?"),
                lines,
                false,
                None,
                Op::DeleteBackupSchedule(id),
            );
        }
        Action::Pay(a) => pay::trigger(app, a),
        Action::CopyReferral => match app.data.referral.data.as_ref().and_then(|r| r.link(app.site().host())) {
            Some(link) => copy(app, &link, false),
            None => {
                app.fetch(Source::Referral);
                app.log(Level::Info, "Referral program is loading, try again in a moment");
            }
        },
        Action::EditAccountName => {
            let cur = app.data.account.data.as_ref().map(|a| a.profile_name().to_string()).unwrap_or_default();
            let f = Form::new(
                "Display name",
                FormKind::AccountName,
                vec![Field::text("name", "Name", cur).req().len(1, 32)],
            )
            .submit_label("Save");
            form(app, f);
        }
        Action::ChangeAccountPassword => {
            let f = Form::new(
                "Change account password",
                FormKind::AccountPassword,
                vec![
                    Field::secret("current", "Current password", "").req(),
                    Field::secret("new", "New password", gen_password(16))
                        .req()
                        .len(8, 32)
                        .hint("Ctrl+G — generate, Ctrl+R — reveal"),
                ],
            )
            .submit_label("Next");
            form(app, f);
        }
        Action::ChangeNs(id) => {
            let current = app.service_view(id).map(Service::nameservers).unwrap_or_default();
            let aeza = app.data.nameservers.list().to_vec();
            if aeza.is_empty() {
                app.fetch(Source::Nameservers);
            }
            let start = if current.is_empty() { aeza.clone() } else { current };
            let hint = if aeza.is_empty() { String::new() } else { format!("Aéza: {}", aeza.join(", ")) };
            let mut fields: Vec<Field> = (0..4)
                .map(|i| {
                    let key = ["ns1", "ns2", "ns3", "ns4"][i];
                    Field::text(key, format!("Nameserver {}", i + 1), start.get(i).cloned().unwrap_or_default())
                })
                .collect();
            fields[0] = fields[0].clone().req().hint(hint);
            fields[1] = fields[1].clone().req();
            let title = format!("Nameservers — {}", app.service_name(id));
            form(app, Form::new(title, FormKind::ChangeNs(id), fields).submit_label("Next"));
        }
        Action::RegenLicenseKey(id) => {
            let name = app.service_name(id);
            let lines = vec!["The current license key stops working; panels using it must get the new one.".into()];
            let op = Op::Command { id, command: "regen-key", body: json!({}), label: "License key" };
            confirm(app, format!("Issue a new license key for {name}?"), lines, true, Some(name), op);
        }
        Action::ChangeLicenseIp(id) => {
            let f = Form::new(
                format!("License IP — {}", app.service_name(id)),
                FormKind::LicenseIp(id),
                vec![Field::text("ip", "New IPv4", "").req().hint("the server the license is bound to")],
            )
            .submit_label("Next");
            form(app, f);
        }
        Action::ActivateBonus(id) => {
            let Some(b) = app.data.bonuses.list().iter().find(|b| b.id == id) else { return };
            if !b.can_activate() {
                app.log(Level::Info, format!("Bonus is {}", util::bonus_state(b).0));
                return;
            }
            let cur = app.currency();
            let mut lines = vec![util::bonus_text(b, &cur)];
            let valid = util::bonus_validity(b);
            if !valid.is_empty() {
                lines.push(format!("Valid: {valid}"));
            }
            let title = format!("Activate {}?", util::bonus_title(&b.type_slug).to_lowercase());
            confirm(app, title, lines, false, None, Op::ActivateBonus(id));
        }
        Action::PromoCode => {
            let f = Form::new("Use promo code", FormKind::PromoCode, vec![Field::text("code", "Code", "").req()])
                .submit_label("Apply");
            form(app, f);
        }
        Action::RenewExpiring => {
            let list = app.data.expiring.list();
            if list.is_empty() {
                app.log(Level::Info, "Nothing is expiring");
                return;
            }
            if let Some(e) = list.iter().find(|e| e.price <= 0.0) {
                let text = format!("API gave no price for {}, renew the services one by one", e.service_name);
                return app.log(Level::Error, text);
            }
            let cur = app.currency();
            let total: f64 = list.iter().map(|e| e.price).sum();
            let items: Vec<(i64, String)> = list.iter().map(|e| (e.id, e.payment_term.clone())).collect();
            let mut lines: Vec<String> = list
                .iter()
                .map(|e| format!("{} — {} · {}", e.service_name, term_label(&e.payment_term), money(e.price, &cur)))
                .collect();
            lines.push(format!("Charged from balance: {}", money(total, &cur)));
            confirm(
                app,
                format!("Renew {} services for one term?", items.len()),
                lines,
                false,
                None,
                Op::BulkProlong(items),
            );
        }
        Action::PanelLink(id) => run_op(app, Op::PanelLink(id)),
        Action::IpMenu { id, key } => {
            let Some(ip) = find_ip(app, id, &key).cloned() else { return };
            let mut items = vec![
                ("Copy address".to_string(), Action::Copy(ip.value.clone())),
                ("Edit PTR (reverse DNS)".to_string(), Action::EditPtr { id, key: key.clone() }),
            ];
            if app.service_view(id).is_some_and(|s| s.ip != ip.value) {
                items.push(("Make main".to_string(), Action::MakeMainIp { id, key: key.clone() }));
            }
            items.push(("Replace with a new one (paid)".to_string(), Action::Pay(PayAction::ReplaceIp { id, key })));
            app.overlay = Some(Overlay::Menu(Menu { title: app.mask(&ip.value), items, cursor: 0 }));
        }
        Action::EditPtr { id, key } => {
            let Some(ip) = find_ip(app, id, &key).cloned() else { return };
            let f = Form::new(
                format!("PTR for {}", app.mask(&ip.value)),
                FormKind::Ptr { id, key },
                vec![Field::text("domain", "Hostname", ip.domain).req().len(1, 255).hint("e.g. mail.example.com")],
            )
            .submit_label("Save");
            form(app, f);
        }
        Action::MakeMainIp { id, key } => {
            let Some(ip) = find_ip(app, id, &key).cloned() else { return };
            let name = app.service_name(id);
            let lines = vec!["The server's primary address changes; a reboot may be needed.".into()];
            let title = format!("Make {} main on {name}?", app.mask(&ip.value));
            confirm(app, title, lines, true, None, Op::MakeMainIp { id, key });
        }
        Action::BackupMenu { id, backup, name } => {
            app.overlay = Some(Overlay::Menu(Menu {
                title: name.clone(),
                items: vec![
                    ("Restore from backup".into(), Action::RestoreBackup { id, backup, name: name.clone() }),
                    ("Delete backup".into(), Action::DeleteBackup { id, backup, name }),
                ],
                cursor: 0,
            }));
        }
        Action::RestoreBackup { id, backup, name } => {
            let sname = app.service_name(id);
            confirm(
                app,
                format!("Restore {sname}?"),
                vec![format!("Backup: {name}"), "Current disk data will be replaced by the backup.".into()],
                true,
                Some(sname),
                Op::RestoreBackup { id, backup },
            );
        }
        Action::DeleteBackup { id, backup, name } => confirm(
            app,
            format!("Delete backup {name}?"),
            vec!["The backup will be deleted permanently.".into()],
            true,
            None,
            Op::DeleteBackup { id, backup },
        ),
        Action::Rename(id) => {
            let cur = app.service_view(id).map(|s| s.name.clone()).unwrap_or_default();
            form(
                app,
                Form::new(
                    "Rename service",
                    FormKind::Rename(id),
                    vec![Field::text("name", "Name", cur).req().len(1, 255)],
                ),
            );
        }
        Action::AutoProlong { id, on } => run_op(app, Op::EditService { id, name: None, auto_prolong: Some(on) }),
        Action::Prolong(id) => {
            app.overlay = Some(Overlay::Loading("Loading prices…".into(), Wait::Prices(id)));
            app.spawn(move |c| async move { Msg::Prices(id, c.service_prices(id).await.map_err(|e| e.to_string())) });
        }
        Action::DeleteService(id) => {
            let name = app.service_name(id);
            confirm(
                app,
                format!("Delete service {name}?"),
                vec!["The service and all its data will be deleted. Irreversible.".into()],
                true,
                Some(name),
                Op::DeleteService(id),
            );
        }
        Action::ServiceMenu(id) => {
            let Some(s) = app.service_view(id) else { return };
            let items = service_actions(s).into_iter().map(|(l, a, _)| (l, a)).collect();
            app.overlay = Some(Overlay::Menu(Menu { title: app.service_name(id), items, cursor: 0 }));
        }
        Action::Copy(text) => copy(app, &text, false),
        Action::CopySecret(text) => copy(app, &text, true),
        Action::ToggleActions => {
            if let Some(d) = app.detail.as_mut() {
                d.actions_open = !d.actions_open;
                d.cursor = 0;
            }
        }
        Action::AddRecord(domain) => {
            let f = record_form(app, domain, None);
            form(app, f);
        }
        Action::RecordMenu { domain, record } => {
            let Some(r) = find_record(app, domain, record) else { return };
            let toggle = if r.is_enabled { "Disable" } else { "Enable" };
            let items = vec![
                ("Edit".into(), Action::EditRecord { domain, record }),
                (toggle.into(), Action::ToggleRecord { domain, record, on: !r.is_enabled }),
                ("Copy value".into(), Action::Copy(r.content.clone())),
                ("Delete".into(), Action::DeleteRecord { domain, record }),
            ];
            app.overlay = Some(Overlay::Menu(Menu { title: format!("{} {}", r.kind, r.name), items, cursor: 0 }));
        }
        Action::EditRecord { domain, record } => {
            if let Some(r) = find_record(app, domain, record).cloned() {
                let f = record_form(app, domain, Some(&r));
                form(app, f);
            }
        }
        Action::ToggleRecord { domain, record, on } => {
            run_op(app, Op::UpdateRecord { domain, record, body: json!({ "isEnabled": on }) });
        }
        Action::DeleteRecord { domain, record } => {
            let title = find_record(app, domain, record).map_or_else(
                || format!("#{record}"),
                |r| format!("{} {} → {}", r.kind, r.name, util::trunc(&r.content, 40)),
            );
            confirm(app, "Delete DNS record?".into(), vec![title], true, None, Op::DeleteRecord { domain, record });
        }
        Action::AddSshKey => form(app, ssh_key_form()),
        Action::EditSshKey(id) => {
            let Some(k) = app.data.ssh_keys.list().iter().find(|k| k.id == id) else { return };
            let f = Form::new(
                format!("Edit SSH key {}", k.name),
                FormKind::SshKey(Some(id)),
                vec![
                    Field::text("name", "Name", k.name.clone()).req().len(1, 255),
                    Field::text("key", "Public key", k.public_key.clone()).req(),
                    Field::toggle("auto", "Add to new servers", k.auto_assign),
                ],
            )
            .submit_label("Save");
            form(app, f);
        }
        Action::CloseSession(id) => {
            let s = app.data.sessions.list().iter().find(|s| s.id == id);
            if s.is_some_and(|s| s.is_current) {
                app.log(Level::Warn, "This is the current session");
                return;
            }
            let what = s.map(|s| format!("{} · {}", app.mask(&s.ip), s.agent)).unwrap_or_default();
            confirm(app, "Close session?".into(), vec![what], true, None, Op::CloseSession(id));
        }
        Action::CloseOtherSessions => confirm(
            app,
            "Close all other sessions?".into(),
            vec!["Every browser except the current one is signed out.".into()],
            true,
            None,
            Op::CloseOtherSessions,
        ),
        Action::NewApiKey => form(app, api_key_item_form(None, "", &[])),
        Action::AddDomain => {
            let f = Form::new(
                "Add domain to DNS hosting",
                FormKind::AddDomain,
                vec![Field::text("name", "Domain", "").req().hint("example.com — then prove ownership and set NS")],
            )
            .submit_label("Add");
            form(app, f);
        }
        Action::DeleteDomain(id) => {
            let name = domain_name(app, id);
            let lines = vec!["The zone and all its DNS records are removed.".into()];
            confirm(app, format!("Delete domain {name}?"), lines, true, Some(name), Op::DeleteDomain(id));
        }
        Action::VerifyDomain(id) => run_op(app, Op::VerifyDomain(id)),
        Action::CheckDelegation(id) => {
            let name = domain_name(app, id);
            run_op(app, Op::CheckDelegation { id, name });
        }
        Action::EditApiKeyItem(id) => {
            let Some(k) = app.data.api_keys.list().iter().find(|k| k.id == id) else { return };
            let f = api_key_item_form(Some(id), &k.name, &k.ips);
            form(app, f);
        }
        Action::ApiKeyActive { id, on } => {
            let name = api_key_name(app, id);
            let op = Op::EditApiKey { id, body: json!({ "isActive": on }) };
            if on {
                run_op(app, op);
            } else {
                let lines = vec!["Requests with this key will be rejected.".into(), IN_USE_NOTE.into()];
                confirm(app, format!("Disable API key {name}?"), lines, true, None, op);
            }
        }
        Action::DeleteApiKey(id) => {
            let name = api_key_name(app, id);
            let lines = vec!["The key stops working for good.".into(), IN_USE_NOTE.into()];
            confirm(app, format!("Delete API key {name}?"), lines, true, Some(name), Op::DeleteApiKey(id));
        }
        Action::DeleteSshKey(id) => {
            let name = app.data.ssh_keys.list().iter().find(|k| k.id == id).map(|k| k.name.clone()).unwrap_or_default();
            confirm(
                app,
                format!("Delete SSH key {name}?"),
                vec!["Servers that already have it keep it.".into()],
                true,
                None,
                Op::DeleteSshKey(id),
            );
        }
        Action::TicketReply(id) => form(
            app,
            Form::new(
                format!("Reply to ticket #{id}"),
                FormKind::TicketReply(id),
                vec![
                    Field::area("body", "Message", "").req().len(3, 4096).hint("Enter — new line, Ctrl+S — send"),
                    attach_field(),
                ],
            )
            .submit_label("Send"),
        ),
        Action::React { ticket, message, reaction } => run_op(app, Op::React { ticket, message, reaction }),
        Action::TicketSolve(id) => {
            confirm(app, format!("Mark ticket solved #{id}?"), vec![], false, None, Op::TicketSolve(id))
        }
        Action::NewTicket(service) => {
            app.overlay = Some(Overlay::Loading("Loading categories…".into(), Wait::Categories));
            app.spawn(move |c| async move {
                Msg::Categories(service, c.ticket_categories().await.map_err(|e| e.to_string()))
            });
        }
        Action::RateTicket(id) => {
            let marks: Vec<Choice> =
                (0..5).map(|v| Choice::new(v.to_string(), format!("{} {}", "★".repeat(v + 1), RATES[v]))).collect();
            let f = Form::new(
                format!("Rate ticket #{id}"),
                FormKind::RateTicket(id),
                vec![Field::select("value", "Rating", marks, 4), Field::area("comment", "Comment", "")],
            )
            .submit_label("Rate");
            form(app, f);
        }
        Action::NotificationsReadAll => run_op(app, Op::NotificationsReadAll),
        Action::Goto(s) => {
            app.set_section(s);
            app.focus = Focus::Content;
        }
        Action::OpenService(id) => {
            app.set_section(Section::Services(None));
            if let Some(pos) = app.items().iter().position(|i| *i == Item::Service(id)) {
                app.set_selected(pos);
            }
            app.open_detail(DetailKind::Service(id));
        }
        Action::SetTheme(t) => app.set_theme(t),
        Action::ToggleStreamer => app.toggle_streamer(),
        Action::CycleKeys => app.cycle_keys(),
        Action::CheckUpdate => match app.update {
            super::app::UpdateState::Available(_) => app.copy_update_command(),
            _ => app.check_update(),
        },
        Action::SwitchProfile(name) => app.switch_profile(&name),
        Action::AddProfile => app.ask_api_key(false),
        kind @ (Action::EditApiKey | Action::EditSite) => {
            let start = if matches!(kind, Action::EditSite) { "site" } else { "key" };
            let mut f = api_key_form(app, false);
            if let Some(field) = f.fields.iter_mut().find(|f| f.key == "profile") {
                field.value = app.profile.clone();
            }
            f.cursor = f.fields.iter().position(|f| f.key == start).unwrap_or(0);
            app.overlay = Some(Overlay::Form(f));
        }
        Action::CycleRefresh => {
            const STEPS: [u64; 5] = [15, 30, 60, 300, 0];
            let i = STEPS.iter().position(|s| *s == app.cfg.refresh_secs).map_or(1, |i| (i + 1) % STEPS.len());
            app.cfg.refresh_secs = STEPS[i];
            app.save_config();
        }
        Action::Refresh => app.refresh_all(),
        Action::Help => app.overlay = Some(Overlay::Help),
        Action::Log => app.overlay = Some(Overlay::Log),
        Action::Quit => request_quit(app),
    }
}

pub fn copy(app: &mut App, text: &str, secret: bool) {
    if let Err(e) = clipboard::copy(text) {
        app.log(Level::Error, format!("clipboard: {e}"));
        return;
    }
    if secret {
        app.clip_clear_at = Some(Instant::now() + Duration::from_secs(CLIPBOARD_SECS));
        app.log(Level::Ok, format!("secret copied · clipboard clears in {CLIPBOARD_SECS} s"));
    } else {
        app.clip_clear_at = None;
        let shown = util::trunc(&app.mask(text), 40);
        app.log(Level::Ok, format!("copied: {shown}"));
    }
}

fn find_record(app: &App, domain: i64, record: i64) -> Option<&DnsRecord> {
    app.records.get(&domain)?.list().iter().find(|r| r.id == record)
}

pub fn api_key_form(app: &App, first_run: bool) -> Form<FormKind> {
    let profile = if first_run { app.profile.clone() } else { String::new() };
    let title = if first_run { "Welcome! An Aéza API key is needed" } else { "Profile and API key" };
    let sites: Vec<Choice> = Site::ALL.iter().map(|s| Choice::new(s.code(), s.host())).collect();
    let current = app.site();
    let idx = Site::ALL.iter().position(|s| *s == current).unwrap_or(0);
    Form::new(
        title,
        FormKind::ApiKey,
        vec![
            Field::text("profile", "Profile name", profile).req(),
            Field::select("site", "Site", sites, idx).hint("←/→ — choose. Accounts and keys are separate"),
            Field::secret("key", "API key", "").req().hint("On the website: Settings → API. Ctrl+R — reveal"),
        ],
    )
    .submit_label("Connect")
}

pub fn open_reinstall_form(app: &mut App, id: i64, os: Vec<Choice>, recipes: Vec<Choice>) {
    if os.is_empty() {
        app.log(Level::Error, "API returned an empty OS list");
        return;
    }
    let mut recipes = recipes;
    recipes.insert(0, Choice::new("", "— no recipe —"));
    let keys: Vec<Choice> =
        app.data.ssh_keys.list().iter().map(|k| Choice::new(k.id.to_string(), k.name.clone())).collect();
    let checks: Vec<bool> = app.data.ssh_keys.list().iter().map(|k| k.auto_assign).collect();
    let name = app.service_name(id);
    let mut fields = vec![
        Field::select("os", "Operating system", os, 0).hint("←/→ — choose"),
        Field::select("recipe", "Recipe", recipes, 0),
        Field::secret("password", "Root password", gen_password(16))
            .req()
            .len(8, 32)
            .hint("Ctrl+G — generate, Ctrl+R — reveal"),
    ];
    if !keys.is_empty() {
        fields.push(Field::checks("keys", "SSH keys (space — toggle)", keys, checks));
    }
    form(
        app,
        Form::new(format!("OS reinstall — {name}"), FormKind::Reinstall { id, name }, fields).submit_label("Next"),
    );
}

const NO_RENEWAL_PRICE: &str = "API gave no price for the renewal, nothing was charged";

pub fn open_prolong_form(app: &mut App, id: i64, prices: Vec<(String, f64)>) {
    if prices.is_empty() {
        return app.log(Level::Error, NO_RENEWAL_PRICE);
    }
    let cur = app.currency();
    let term = app.service_view(id).map(|s| s.payment_term.clone()).unwrap_or_default();
    let opts: Vec<Choice> = prices
        .iter()
        .map(|(t, p)| Choice::new(t.clone(), format!("{} — {}", term_label(t), money(*p, &cur))))
        .collect();
    let idx = opts.iter().position(|o| o.value == term).unwrap_or(0);
    form(
        app,
        Form::new(
            format!("Renewal — {}", app.service_name(id)),
            FormKind::Prolong { id, prices },
            vec![Field::select("term", "Term", opts, idx), Field::number("count", "Number of periods", "1").req()],
        )
        .submit_label("Next"),
    );
}

fn record_form(app: &App, domain: i64, r: Option<&DnsRecord>) -> Form<FormKind> {
    const TYPES: [&str; 8] = ["A", "AAAA", "CNAME", "MX", "TXT", "SRV", "ALIAS", "DNAME"];
    let api = app.data.record_types.list();
    let mut types: Vec<Choice> = if api.is_empty() {
        TYPES.iter().map(|t| Choice::new(*t, *t)).collect()
    } else {
        api.iter()
            .filter(|t| !t.name.is_empty())
            .map(|t| {
                let about = util::trunc(t.description.split(['.', ',']).next().unwrap_or_default().trim(), 40);
                let label = if about.is_empty() { t.name.clone() } else { format!("{} — {about}", t.name) };
                Choice::new(t.name.clone(), label)
            })
            .collect()
    };
    if let Some(r) = r
        && !types.iter().any(|t| t.value == r.kind)
    {
        types.push(Choice::new(r.kind.clone(), r.kind.clone()));
    }
    let idx = r.and_then(|r| types.iter().position(|t| t.value == r.kind)).unwrap_or(0);
    let opt = |v: Option<i64>| v.map(|x| x.to_string()).unwrap_or_default();
    let title = if r.is_some() { "Edit DNS record" } else { "New DNS record" };
    Form::new(
        title,
        FormKind::Record { domain, record: r.map(|r| r.id) },
        vec![
            Field::select("type", "Type", types, idx),
            Field::text("name", "Name", r.map(|r| r.name.clone()).unwrap_or_else(|| "@".into()))
                .req()
                .hint("@ — the domain itself, www — subdomain"),
            Field::text("content", "Value", r.map(|r| r.content.clone()).unwrap_or_default()).req(),
            Field::number("ttl", "TTL", r.map_or_else(|| "3600".to_string(), |r| r.ttl.to_string())),
            Field::number("priority", "Priority (MX, SRV)", opt(r.and_then(|r| r.priority))),
            Field::number("weight", "Weight (SRV)", opt(r.and_then(|r| r.weight))),
            Field::number("port", "Port (SRV)", opt(r.and_then(|r| r.port))),
            Field::text("note", "Note", r.and_then(|r| r.note.clone()).unwrap_or_default()),
            Field::toggle("enabled", "Enabled", r.is_none_or(|r| r.is_enabled)),
        ],
    )
}

fn ssh_key_form() -> Form<FormKind> {
    let local = dirs::home_dir().and_then(|h| {
        ["id_ed25519.pub", "id_ecdsa.pub", "id_rsa.pub"]
            .iter()
            .find_map(|f| std::fs::read_to_string(h.join(".ssh").join(f)).ok())
    });
    let key = local.as_deref().map(str::trim).unwrap_or_default().to_string();
    let name = key.split_whitespace().nth(2).unwrap_or_default().to_string();
    Form::new(
        "New SSH key",
        FormKind::SshKey(None),
        vec![
            Field::text("name", "Name", name).req().len(1, 255),
            Field::text("key", "Public key", key).req().hint("ssh-ed25519 AAAA… — paste from clipboard"),
            Field::toggle("auto", "Add to new servers", true),
        ],
    )
    .submit_label("Add")
}

fn attach_field() -> Field {
    Field::text("files", "Attach files", "").hint("paths, comma-separated, ~ allowed; up to 20 MB each")
}

async fn upload_all(c: &Client, files: &[std::path::PathBuf]) -> crate::api::Result<Vec<i64>> {
    let mut ids = Vec::with_capacity(files.len());
    for path in files {
        ids.push(c.upload_file(path).await?);
    }
    Ok(ids)
}

pub fn paid(status: Option<String>) -> OpOut {
    match status {
        Some(s) if s != "performed" => OpOut::Warn(format!("invoice {s}, not paid from balance")),
        _ => OpOut::Done,
    }
}

const RATES: [&str; 5] = ["awful", "poor", "okay", "good", "great"];

pub fn open_ticket_form(app: &mut App, service: Option<i64>, categories: Vec<Choice>) {
    let title = match service {
        Some(id) => format!("New ticket — {}", app.service_name(id)),
        None => "New ticket".into(),
    };
    let mut fields = Vec::new();
    if !categories.is_empty() {
        fields.push(Field::select("category", "Category", categories, 0));
    }
    fields.push(Field::text("name", "Subject", "").req().len(3, 64));
    fields.push(Field::area("body", "Message", "").req().len(3, 4096).hint("Enter — new line, Ctrl+S — send"));
    fields.push(attach_field());
    form(app, Form::new(title, FormKind::NewTicket(service), fields).submit_label("Send"));
}

pub fn confirm_backups_on(app: &mut App, id: i64, price: Option<f64>) {
    let name = app.service_name(id);
    let Some(price) = price else {
        return app.log(Level::Error, "API gave no price for backups, nothing was enabled");
    };
    let line = format!("Charged from balance: {}", money(price, &app.currency()));
    confirm(app, format!("Enable backups on {name}?"), vec![line], false, None, Op::SetBackups { id, on: true });
}

pub fn find_ip<'a>(app: &'a App, id: i64, key: &str) -> Option<&'a Ipv4> {
    app.extra.get(&id)?.ipv4.list().iter().find(|ip| ip.key == key)
}

fn domain_name(app: &App, id: i64) -> String {
    app.data.domains.list().iter().find(|d| d.id == id).map_or_else(|| format!("#{id}"), |d| d.name.clone())
}

pub fn domain_steps(d: &Domain, ns: &[String]) -> Info {
    let mut rows = vec![InfoRow::new("Domain", d.name.clone())];
    if let Some(t) = &d.verification_token {
        rows.push(InfoRow::new("1. TXT name", format!("_verify.{}", d.name)));
        rows.push(InfoRow::new("1. TXT value", t.clone()));
    }
    if !ns.is_empty() {
        rows.push(InfoRow::new("2. Nameservers", ns.join(", ")));
    }
    Info::new(format!("Domain {} added", d.name), rows)
        .note("Add the TXT record at the current DNS host, then Verify; after that point NS to Aéza")
}

const IN_USE_NOTE: &str = "If azc uses this key, it loses access too.";

fn api_key_name(app: &App, id: i64) -> String {
    app.data.api_keys.list().iter().find(|k| k.id == id).map_or_else(|| format!("#{id}"), |k| k.name.clone())
}

fn api_key_item_form(id: Option<i64>, name: &str, ips: &[String]) -> Form<FormKind> {
    let title = if id.is_some() { format!("Edit API key {name}") } else { "New API key".into() };
    Form::new(
        title,
        FormKind::ApiKeyItem(id),
        vec![
            Field::text("name", "Name", name).req(),
            Field::text("ips", "Allowed IPs", ips.join(", ")).hint("IPs or CIDRs, comma-separated; empty — any"),
        ],
    )
    .submit_label(if id.is_some() { "Save" } else { "Create" })
}

fn num(f: &Form<FormKind>, key: &str) -> Option<i64> {
    f.get(key).parse().ok()
}

pub fn submit_form(app: &mut App) {
    let Some(Overlay::Form(mut f)) = app.overlay.take() else { return };
    if !f.validate() {
        app.overlay = Some(Overlay::Form(f));
        return;
    }
    match f.kind.clone() {
        FormKind::ApiKey => {
            let profile = f.get("profile");
            let key = f.get("key");
            app.cfg.set_api_key(&profile, &key);
            app.cfg.set_site(&profile, Site::from_code(&f.get("site")));
            app.cfg.forced_site = None;
            app.cfg.active_profile = Some(profile.clone());
            app.save_config();
            app.profile = profile;
            app.key_from_env = false;
            app.connect(&key);
            app.log(Level::Info, format!("profile saved: {}", app.cfg.file().display()));
        }
        FormKind::Reinstall { id, name } => {
            let os = f.get("os");
            let os_label =
                f.field("os").and_then(|x| x.options.get(x.idx)).map(|o| o.label.clone()).unwrap_or_default();
            let keys: Vec<i64> = f.get("keys").split(',').filter_map(|s| s.parse().ok()).collect();
            let op = Op::Reinstall { id, os, recipe: f.get("recipe"), password: f.get("password"), keys };
            confirm(
                app,
                format!("Reinstall OS on {name}?"),
                vec![format!("New OS: {os_label}"), "All data on the disk will be destroyed.".into()],
                true,
                Some(name),
                op,
            );
        }
        FormKind::ChangePassword(id) => {
            let name = app.service_name(id);
            confirm(
                app,
                format!("Change root password on {name}?"),
                vec!["The server may be rebooted.".into()],
                false,
                None,
                Op::ChangePassword { id, password: f.get("password") },
            );
        }
        FormKind::CreateBackup(id) => run_op(app, Op::CreateBackup { id, name: f.get("name") }),
        FormKind::Rename(id) => run_op(app, Op::EditService { id, name: Some(f.get("name")), auto_prolong: None }),
        FormKind::Prolong { id, prices } => {
            let term = f.get("term");
            let count = num(&f, "count").unwrap_or(1).clamp(1, 1000) as u32;
            let cur = app.currency();
            let Some((_, price)) = prices.iter().find(|(t, _)| *t == term) else {
                return app.log(Level::Error, NO_RENEWAL_PRICE);
            };
            let lines = vec![
                format!("Term: {count} × {}", term_label(&term)),
                format!("Charged from balance: {}", money(price * f64::from(count), &cur)),
            ];
            let name = app.service_name(id);
            confirm(app, format!("Renew {name}?"), lines, false, None, Op::Prolong { id, term, count });
        }
        FormKind::Record { domain, record } => {
            let mut body = json!({
                "type": f.get("type"),
                "name": f.get("name"),
                "content": f.get("content"),
                "isEnabled": f.on("enabled"),
            });
            if let Some(ttl) = num(&f, "ttl") {
                body["ttl"] = json!(ttl);
            }
            for key in ["priority", "weight", "port"] {
                if let Some(v) = num(&f, key) {
                    body[key] = json!(v);
                } else if record.is_some() {
                    body[key] = serde_json::Value::Null;
                }
            }
            let note = f.get("note");
            if !note.is_empty() {
                body["note"] = json!(note);
            } else if record.is_some() {
                body["note"] = serde_json::Value::Null;
            }
            match record {
                Some(record) => run_op(app, Op::UpdateRecord { domain, record, body }),
                None => run_op(app, Op::CreateRecord { domain, body }),
            }
        }
        FormKind::SshKey(Some(id)) => {
            run_op(app, Op::EditSshKey { id, name: f.get("name"), key: f.get("key"), auto: f.on("auto") });
        }
        FormKind::ApiKeyItem(target) => {
            let name = f.get("name");
            let ips: Vec<String> = f
                .get("ips")
                .split([',', ' ', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            match target {
                None => run_op(app, Op::CreateApiKey { name, ips }),
                Some(id) => run_op(app, Op::EditApiKey { id, body: json!({ "name": name, "ips": ips }) }),
            }
        }
        FormKind::BackupSchedule(id) => {
            let kind = f.get("type");
            let limit = num(&f, "limit").unwrap_or(1).clamp(1, 5);
            let mut body = json!({ "type": kind, "limit": limit });
            match kind.as_str() {
                "weekly" => body["weekDay"] = json!(num(&f, "week").unwrap_or(1).clamp(1, 7)),
                "monthly" => body["monthDay"] = json!(num(&f, "month").unwrap_or(1).clamp(1, 30)),
                _ => {}
            }
            run_op(app, Op::BackupSchedule { id, body });
        }
        FormKind::Pay(kind) => pay::submit(app, f, kind),
        FormKind::AccountName => run_op(app, Op::AccountName(f.get("name").trim().to_string())),
        FormKind::AccountPassword => {
            let op = Op::AccountPassword { current: f.get("current"), new: f.get("new") };
            let lines = vec![format!("This is the password for {}; API keys keep working.", app.site().panel())];
            confirm(app, "Change the account password?".into(), lines, true, None, op);
        }
        FormKind::ChangeNs(id) => {
            let ns: Vec<String> = ["ns1", "ns2", "ns3", "ns4"]
                .iter()
                .map(|k| f.get(k).trim().trim_end_matches('.').to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            let name = app.service_name(id);
            let lines = vec![ns.join(", "), "DNS changes can take up to 24–48 hours to spread.".into()];
            let op = Op::Command { id, command: "ns.change", body: json!({ "ns": ns }), label: "Nameservers" };
            confirm(app, format!("Change nameservers of {name}?"), lines, false, None, op);
        }
        FormKind::LicenseIp(id) => {
            let ip = f.get("ip").trim().to_string();
            if ip.parse::<std::net::Ipv4Addr>().is_err() {
                f.error = Some("«New IPv4»: not an IPv4 address".into());
                app.overlay = Some(Overlay::Form(f));
                return;
            }
            let name = app.service_name(id);
            let op = Op::Command { id, command: "change-ip", body: json!({ "ip": ip }), label: "License IP" };
            confirm(app, format!("Bind the license {name} to {ip}?"), Vec::new(), false, None, op);
        }
        FormKind::PromoCode => run_op(app, Op::PromoCode(f.get("code").trim().to_string())),
        FormKind::Ptr { id, key } => run_op(app, Op::EditPtr { id, key, domain: f.get("domain").trim().to_string() }),
        FormKind::AddDomain => run_op(app, Op::AddDomain(f.get("name").trim().trim_end_matches('.').to_lowercase())),
        FormKind::SshKey(None) => {
            run_op(app, Op::CreateSshKey { name: f.get("name"), key: f.get("key"), auto: f.on("auto") })
        }
        FormKind::TicketReply(_) | FormKind::NewTicket(_) => {
            let files = match util::attachment_paths(&f.get("files")) {
                Ok(v) => v,
                Err(e) => {
                    f.error = Some(e);
                    f.cursor = f.fields.iter().position(|x| x.key == "files").unwrap_or(0);
                    app.overlay = Some(Overlay::Form(f));
                    return;
                }
            };
            let op = match f.kind {
                FormKind::TicketReply(id) => Op::TicketReply { id, body: f.get("body"), files },
                FormKind::NewTicket(service) => {
                    let category = f.field("category").and_then(|_| f.get("category").parse().ok());
                    Op::CreateTicket { name: f.get("name"), body: f.get("body"), service, category, files }
                }
                _ => return,
            };
            run_op(app, op);
        }
        FormKind::RateTicket(id) => {
            let value = num(&f, "value").unwrap_or(4).clamp(0, 4);
            run_op(app, Op::RateTicket { id, value, comment: f.get("comment").trim().to_string() });
        }
    }
}

pub fn accept_confirm(app: &mut App) {
    let Some(Overlay::Confirm(c)) = app.overlay.take() else { return };
    if let Some(t) = &c.typed
        && c.input.trim() != t.trim()
    {
        app.overlay = Some(Overlay::Confirm(c));
        return;
    }
    match c.op {
        Some(op) => run_op(app, op),
        None => app.quit = true,
    }
}

pub fn request_quit(app: &mut App) {
    if !app.cfg.confirm_quit {
        app.quit = true;
        return;
    }
    app.overlay = Some(Overlay::Confirm(Confirm {
        title: "Quit".into(),
        lines: vec!["Quit azc?".into()],
        danger: false,
        typed: None,
        input: String::new(),
        op: None,
    }));
}

pub fn open_palette(app: &mut App) {
    let mut items: Vec<(String, Action)> = Vec::new();
    let go = "Go to: ";
    for s in app.nav_sections() {
        items.push((format!("{go}{}", super::ui::section_title(&s)), Action::Goto(s)));
    }
    for s in app.data.services.list() {
        let label = format!("Service: {} {}", s.name, app.mask(&s.ip));
        items.push((label, Action::OpenService(s.id)));
    }
    let current = match (&app.detail, app.selected_item()) {
        (Some(d), _) => match d.kind {
            DetailKind::Service(id) => Some(id),
            _ => None,
        },
        (None, Some(Item::Service(id))) if app.focus != Focus::Sidebar => Some(id),
        _ => None,
    };
    if let Some(s) = current.and_then(|id| app.service_view(id)) {
        let name = s.title();
        for (label, action, _) in service_actions(s) {
            items.push((format!("{name}: {label}"), action));
        }
    }
    items.extend([
        ("Refresh all".to_string(), Action::Refresh),
        ("Order a service".to_string(), Action::Pay(PayAction::Order)),
        ("Top up balance".to_string(), Action::Pay(PayAction::TopUp(None))),
        ("Auto top-up and cards".to_string(), Action::Pay(PayAction::Autopay)),
        ("Withdraw referral earnings".to_string(), Action::Pay(PayAction::Withdraw)),
        ("New SSH key".to_string(), Action::AddSshKey),
        ("New API key".to_string(), Action::NewApiKey),
        ("Add domain".to_string(), Action::AddDomain),
        ("Renew all expiring".to_string(), Action::RenewExpiring),
        ("Use promo code".to_string(), Action::PromoCode),
        ("Copy referral link".to_string(), Action::CopyReferral),
        ("Account: change password".to_string(), Action::ChangeAccountPassword),
        ("Account: display name".to_string(), Action::EditAccountName),
        ("Close other sessions".to_string(), Action::CloseOtherSessions),
        ("New ticket".to_string(), Action::NewTicket(None)),
        ("Mark all notifications read".to_string(), Action::NotificationsReadAll),
        ("Add profile".to_string(), Action::AddProfile),
        ("Event log".to_string(), Action::Log),
        ("Streamer mode: on/off".to_string(), Action::ToggleStreamer),
        ("Navigation: arrows / vim / both".to_string(), Action::CycleKeys),
        ("Check for updates".to_string(), Action::CheckUpdate),
        ("Help".to_string(), Action::Help),
        ("Quit".to_string(), Action::Quit),
    ]);
    for t in Theme::ALL {
        items.push((format!("Theme: {}", t.label()), Action::SetTheme(t)));
    }
    for p in app.cfg.profiles.keys() {
        if *p != app.profile {
            items.push((format!("Profile: {p}"), Action::SwitchProfile(p.clone())));
        }
    }
    app.overlay = Some(Overlay::Palette(PaletteState { query: String::new(), items, cursor: 0 }));
}
