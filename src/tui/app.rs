use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    time::{Duration, Instant},
};

use chrono::Local;
use ratatui::crossterm::event::KeyEvent;
use tokio::sync::mpsc::UnboundedSender;

use super::{
    actions::{self, Action, After, FormKind, Op, OpOut},
    forms::Form,
    pay::{self, InvoiceWatch, Step},
    settings::Setting,
    theme::Theme,
};
use crate::{
    api::{
        ApiError, Client, DEFAULT_BASE_URL,
        billing::{Autopay, Catalog, Invoice},
        models::*,
    },
    clipboard,
    config::Config,
    update::{Release, Updater},
    util, version,
};

pub type Res<T> = Result<T, String>;

pub const CLIPBOARD_SECS: u64 = 45;
const FAST_SECS: u64 = 5;
const STATUS_SECS: u64 = 8;
const COUNTERS_MIN_SECS: u64 = 120;

fn e<T>(r: Result<T, ApiError>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

pub const ALERT_SLOTS: [&str; 9] =
    ["home", "services", "service", "domains", "domain", "support", "payment", "settings", "limits"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Account,
    Services,
    Expiring,
    Domains,
    SshKeys,
    Transactions,
    Tickets,
    Notifications,
    ApiKeys,
    Sessions,
    ServiceTypes,
    Nameservers,
    Alerts,
    Limits,
    Bonuses,
    SupportTime,
    RecordTypes,
    Referral,
    Autopay,
}

impl Source {
    pub const COUNTERS: [Self; 9] = [
        Self::Services,
        Self::Domains,
        Self::SshKeys,
        Self::Transactions,
        Self::Tickets,
        Self::Notifications,
        Self::ApiKeys,
        Self::Sessions,
        Self::Bonuses,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Services => "services",
            Self::Expiring => "renewals",
            Self::Domains => "DNS",
            Self::SshKeys => "SSH keys",
            Self::Transactions => "transactions",
            Self::Tickets => "tickets",
            Self::Notifications => "notifications",
            Self::ApiKeys => "API keys",
            Self::Sessions => "sessions",
            Self::ServiceTypes => "service types",
            Self::Nameservers => "nameservers",
            Self::Alerts => "notices",
            Self::Limits => "limits",
            Self::Bonuses => "bonuses",
            Self::SupportTime => "support response time",
            Self::RecordTypes => "DNS record types",
            Self::Referral => "referral program",
            Self::Autopay => "auto top-up",
        }
    }

    async fn fetch(self, c: Client) -> Res<Loaded> {
        e(match self {
            Self::Account => c.account().await.map(Loaded::Account),
            Self::Services => c.services().await.map(Loaded::Services),
            Self::Expiring => c.expiring().await.map(Loaded::Expiring),
            Self::Domains => c.domains().await.map(Loaded::Domains),
            Self::SshKeys => c.ssh_keys().await.map(Loaded::SshKeys),
            Self::Transactions => c.transactions().await.map(Loaded::Transactions),
            Self::Tickets => c.tickets().await.map(Loaded::Tickets),
            Self::Notifications => c.notifications().await.map(Loaded::Notifications),
            Self::ApiKeys => c.api_keys().await.map(Loaded::ApiKeys),
            Self::Sessions => c.sessions().await.map(Loaded::Sessions),
            Self::ServiceTypes => c.service_types().await.map(Loaded::ServiceTypes),
            Self::Nameservers => c.nameservers().await.map(Loaded::Nameservers),
            Self::Alerts => c.alerts(&ALERT_SLOTS).await.map(Loaded::Alerts),
            Self::Limits => c.limits().await.map(Loaded::Limits),
            Self::Bonuses => c.bonuses().await.map(Loaded::Bonuses),
            Self::SupportTime => c.support_response_time().await.map(Loaded::SupportTime),
            Self::RecordTypes => c.record_types().await.map(Loaded::RecordTypes),
            Self::Autopay => c.autopay().await.map(Loaded::Autopay),
            Self::Referral => c.referral().await.map(|r| Loaded::Referral(Box::new(r))),
        })
    }
}

pub enum Loaded {
    Account(Account),
    Services(Vec<Service>),
    Expiring(Vec<Expiring>),
    Domains(Vec<Domain>),
    SshKeys(Vec<SshKey>),
    Transactions(Vec<Transaction>),
    Tickets(Tickets),
    Notifications(Vec<Notification>),
    ApiKeys(Vec<ApiKey>),
    Sessions(Vec<Session>),
    ServiceTypes(Vec<ServiceType>),
    Nameservers(Vec<String>),
    Alerts(Vec<SystemAlert>),
    Limits(Vec<ServiceLimit>),
    Bonuses(Vec<Bonus>),
    SupportTime(Option<f64>),
    RecordTypes(Vec<RecordType>),
    Referral(Box<Referral>),
    Autopay(Autopay),
}

pub enum UpdateMsg {
    Checked(Res<Release>),
    BinaryHash(Res<String>),
}

#[allow(clippy::large_enum_variant)]
pub enum Msg {
    Key(KeyEvent),
    Paste(String),
    Redraw,
    Loaded(Source, Res<Loaded>),
    ServiceFull(i64, Res<Service>),
    Backups(i64, Res<Vec<Backup>>),
    Ipv4(i64, Res<Vec<Ipv4>>),
    Ipv6(i64, Res<Vec<Ipv6>>),
    Breakdown(i64, Res<PriceBreakdown>),
    Stats(i64, &'static str, Res<Vec<f64>>),
    Records(i64, Res<Vec<DnsRecord>>),
    Messages(i64, Res<Vec<TicketMessage>>),
    ReinstallData(i64, Res<(Vec<Choice>, Vec<Choice>)>),
    Prices(i64, Res<Vec<(String, f64)>>),
    BackupsPrice(i64, Res<Option<f64>>),
    Categories(Option<i64>, Res<Vec<Choice>>),
    Step(u64, Box<Res<Step>>),
    Invoice(i64, Res<Invoice>),
    OpDone { label: String, result: Res<OpOut>, after: After },
    Update(UpdateMsg),
    Scoped(u64, Box<Msg>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DomainKind {
    #[default]
    All,
    Purchased,
    Added,
}

impl DomainKind {
    pub const ALL: [Self; 3] = [Self::All, Self::Purchased, Self::Added];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Purchased => "Purchased",
            Self::Added => "Added",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Section {
    Overview,
    Services(Option<String>),
    Domains(DomainKind),
    SshKeys,
    Finance,
    Tickets,
    Notifications,
    ApiKeys,
    Sessions,
    Bonuses,
    Referral,
    Settings,
}

impl Section {
    pub const fn sources(&self) -> &'static [Source] {
        match self {
            Self::Overview => &[
                Source::Alerts,
                Source::Services,
                Source::Expiring,
                Source::Domains,
                Source::Transactions,
                Source::Tickets,
                Source::Notifications,
            ],
            Self::Services(_) => &[Source::Services],
            Self::Domains(DomainKind::All) => &[Source::Services, Source::Domains],
            Self::Domains(DomainKind::Purchased) => &[Source::Services],
            Self::Domains(DomainKind::Added) => &[Source::Domains],
            Self::SshKeys => &[Source::SshKeys],
            Self::Finance => &[Source::Transactions, Source::Limits, Source::Autopay],
            Self::Tickets => &[Source::Tickets, Source::SupportTime],
            Self::Notifications => &[Source::Notifications],
            Self::ApiKeys => &[Source::ApiKeys],
            Self::Sessions => &[Source::Sessions],
            Self::Bonuses => &[Source::Bonuses],
            Self::Referral => &[Source::Referral, Source::Account],
            Self::Settings => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Content,
    Detail,
}

pub struct Slot<T> {
    pub data: Option<T>,
    pub loading: bool,
    pub error: Option<String>,
    pub at: Option<Instant>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { data: None, loading: false, error: None, at: None }
    }
}

impl<T> Slot<T> {
    pub const fn start(&mut self) {
        self.loading = true;
    }

    pub fn set(&mut self, r: Res<T>) {
        self.loading = false;
        match r {
            Ok(v) => {
                self.data = Some(v);
                self.error = None;
                self.at = Some(Instant::now());
            }
            Err(err) => self.error = Some(err),
        }
    }
}

impl<T> Slot<Vec<T>> {
    pub fn list(&self) -> &[T] {
        self.data.as_deref().unwrap_or(&[])
    }
}

#[derive(Default)]
pub struct Data {
    pub account: Slot<Account>,
    pub services: Slot<Vec<Service>>,
    pub expiring: Slot<Vec<Expiring>>,
    pub domains: Slot<Vec<Domain>>,
    pub ssh_keys: Slot<Vec<SshKey>>,
    pub transactions: Slot<Vec<Transaction>>,
    pub tickets: Slot<Tickets>,
    pub notifications: Slot<Vec<Notification>>,
    pub api_keys: Slot<Vec<ApiKey>>,
    pub sessions: Slot<Vec<Session>>,
    pub service_types: Slot<Vec<ServiceType>>,
    pub nameservers: Slot<Vec<String>>,
    pub alerts: Slot<Vec<SystemAlert>>,
    pub limits: Slot<Vec<ServiceLimit>>,
    pub bonuses: Slot<Vec<Bonus>>,
    pub support_time: Slot<Option<f64>>,
    pub record_types: Slot<Vec<RecordType>>,
    pub referral: Slot<Box<Referral>>,
    pub autopay: Slot<Autopay>,
}

impl Data {
    fn state(&mut self, src: Source) -> (&mut bool, Option<Instant>) {
        macro_rules! st {
            ($s:expr) => {
                (&mut $s.loading, $s.at)
            };
        }
        match src {
            Source::Account => st!(self.account),
            Source::Services => st!(self.services),
            Source::Expiring => st!(self.expiring),
            Source::Domains => st!(self.domains),
            Source::SshKeys => st!(self.ssh_keys),
            Source::Transactions => st!(self.transactions),
            Source::Tickets => st!(self.tickets),
            Source::Notifications => st!(self.notifications),
            Source::ApiKeys => st!(self.api_keys),
            Source::Sessions => st!(self.sessions),
            Source::ServiceTypes => st!(self.service_types),
            Source::Nameservers => st!(self.nameservers),
            Source::Alerts => st!(self.alerts),
            Source::Limits => st!(self.limits),
            Source::Bonuses => st!(self.bonuses),
            Source::SupportTime => st!(self.support_time),
            Source::RecordTypes => st!(self.record_types),
            Source::Referral => st!(self.referral),
            Source::Autopay => st!(self.autopay),
        }
    }

    pub fn loading(&mut self, src: Source) -> bool {
        *self.state(src).0
    }

    fn stale(&mut self, src: Source, max_age: Duration) -> bool {
        let (loading, at) = self.state(src);
        !*loading && at.is_none_or(|t| t.elapsed() >= max_age)
    }

    fn apply(&mut self, src: Source, r: Res<Loaded>) {
        match r {
            Ok(Loaded::Account(v)) => self.account.set(Ok(v)),
            Ok(Loaded::Services(v)) => self.services.set(Ok(v)),
            Ok(Loaded::Expiring(v)) => self.expiring.set(Ok(v)),
            Ok(Loaded::Domains(v)) => self.domains.set(Ok(v)),
            Ok(Loaded::SshKeys(v)) => self.ssh_keys.set(Ok(v)),
            Ok(Loaded::Transactions(v)) => self.transactions.set(Ok(v)),
            Ok(Loaded::Tickets(v)) => self.tickets.set(Ok(v)),
            Ok(Loaded::Notifications(v)) => self.notifications.set(Ok(v)),
            Ok(Loaded::ApiKeys(v)) => self.api_keys.set(Ok(v)),
            Ok(Loaded::Sessions(v)) => self.sessions.set(Ok(v)),
            Ok(Loaded::ServiceTypes(v)) => self.service_types.set(Ok(v)),
            Ok(Loaded::Nameservers(v)) => self.nameservers.set(Ok(v)),
            Ok(Loaded::Alerts(v)) => self.alerts.set(Ok(v)),
            Ok(Loaded::Limits(v)) => self.limits.set(Ok(v)),
            Ok(Loaded::Bonuses(v)) => self.bonuses.set(Ok(v)),
            Ok(Loaded::SupportTime(v)) => self.support_time.set(Ok(v)),
            Ok(Loaded::RecordTypes(v)) => self.record_types.set(Ok(v)),
            Ok(Loaded::Referral(v)) => self.referral.set(Ok(v)),
            Ok(Loaded::Autopay(v)) => self.autopay.set(Ok(v)),
            Err(err) => match src {
                Source::Account => self.account.set(Err(err)),
                Source::Services => self.services.set(Err(err)),
                Source::Expiring => self.expiring.set(Err(err)),
                Source::Domains => self.domains.set(Err(err)),
                Source::SshKeys => self.ssh_keys.set(Err(err)),
                Source::Transactions => self.transactions.set(Err(err)),
                Source::Tickets => self.tickets.set(Err(err)),
                Source::Notifications => self.notifications.set(Err(err)),
                Source::ApiKeys => self.api_keys.set(Err(err)),
                Source::Sessions => self.sessions.set(Err(err)),
                Source::ServiceTypes => self.service_types.set(Err(err)),
                Source::Nameservers => self.nameservers.set(Err(err)),
                Source::Alerts => self.alerts.set(Err(err)),
                Source::Limits => self.limits.set(Err(err)),
                Source::Bonuses => self.bonuses.set(Err(err)),
                Source::SupportTime => self.support_time.set(Err(err)),
                Source::RecordTypes => self.record_types.set(Err(err)),
                Source::Referral => self.referral.set(Err(err)),
                Source::Autopay => self.autopay.set(Err(err)),
            },
        }
    }
}

#[derive(Default)]
pub struct ServiceExtra {
    pub full: Slot<Service>,
    pub backups: Slot<Vec<Backup>>,
    pub ipv4: Slot<Vec<Ipv4>>,
    pub ipv6: Slot<Vec<Ipv6>>,
    pub price: Slot<PriceBreakdown>,
    pub stats: HashMap<&'static str, Vec<f64>>,
    pub stats_pending: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailKind {
    Service(i64),
    Domain(i64),
    Ticket(i64),
    SshKey(i64),
    ApiKey(i64),
    Session(i64),
}

pub struct Detail {
    pub kind: DetailKind,
    pub cursor: usize,
    pub scroll: u16,
    pub title: String,
    pub actions_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

pub struct LogEntry {
    pub at: chrono::DateTime<Local>,
    pub level: Level,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Service(i64),
    Domain(i64),
    SshKey(i64),
    Transaction(i64),
    Ticket(i64),
    Notification(i64),
    ApiKey(i64),
    Session(i64),
    Bonus(i64),
    Referral(i64),
    Setting(Setting),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Reinstall(i64),
    Prices(i64),
    BackupsPrice(i64),
    Categories,
    Step(u64),
}

pub struct Confirm {
    pub title: String,
    pub lines: Vec<String>,
    pub danger: bool,
    pub typed: Option<String>,
    pub input: String,
    pub op: Option<Op>,
}

pub struct Menu {
    pub title: String,
    pub items: Vec<(String, Action)>,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoRow {
    pub label: String,
    pub value: String,
    pub secret: bool,
    pub sensitive: bool,
}

impl InfoRow {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: value.into(), secret: false, sensitive: false }
    }

    pub fn sensitive(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { sensitive: true, ..Self::new(label, value) }
    }

    pub fn secret(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { secret: true, sensitive: true, ..Self::new(label, value) }
    }
}

pub struct Info {
    pub title: String,
    pub rows: Vec<InfoRow>,
    pub cursor: usize,
    pub note: Option<String>,
    pub qr: Option<String>,
    pub open: Option<String>,
    pub invoice: Option<i64>,
}

impl Info {
    pub fn new(title: impl Into<String>, rows: Vec<InfoRow>) -> Self {
        Self { title: title.into(), rows, cursor: 0, note: None, qr: None, open: None, invoice: None }
    }

    #[must_use]
    pub fn link(mut self, url: String) -> Self {
        self.qr = Some(url.clone());
        self.open = Some(url);
        self
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

pub struct PaletteState {
    pub query: String,
    pub items: Vec<(String, Action)>,
    pub cursor: usize,
}

impl PaletteState {
    pub fn filtered(&self) -> Vec<&(String, Action)> {
        let q = self.query.to_lowercase();
        self.items.iter().filter(|(label, _)| fuzzy(&label.to_lowercase(), &q)).collect()
    }
}

pub fn fuzzy(hay: &str, needle: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().filter(|c| !c.is_whitespace()).all(|c| it.any(|h| h == c))
}

pub enum Overlay {
    Help,
    Log,
    Confirm(Confirm),
    Form(Form<FormKind>),
    Menu(Menu),
    Info(Info),
    Palette(PaletteState),
    Loading(String, Wait),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    Latest(String),
    Available(Release),
    Failed(String),
}

pub struct App {
    pub client: Option<Client>,
    pub tx: UnboundedSender<Msg>,
    pub generation: u64,
    pub pending_info: Option<Info>,
    pub steps: u64,
    pub catalog: Catalog,
    pub invoices: Vec<InvoiceWatch>,
    pub cfg: Config,
    pub profile: String,
    pub key_from_env: bool,
    pub base_url: String,
    pub section: Section,
    pub focus: Focus,
    pub sel: HashMap<Section, usize>,
    pub filter: String,
    pub filter_input: bool,
    pub data: Data,
    pub extra: HashMap<i64, ServiceExtra>,
    pub records: HashMap<i64, Slot<Vec<DnsRecord>>>,
    pub messages: HashMap<i64, Slot<Vec<TicketMessage>>>,
    pub detail: Option<Detail>,
    pub overlay: Option<Overlay>,
    pub log: VecDeque<LogEntry>,
    pub status: Option<(String, Level, Instant)>,
    pub last_refresh: Option<Instant>,
    pub last_counters: Option<Instant>,
    pub fast_until: Option<Instant>,
    pub clip_clear_at: Option<Instant>,
    pub reveal_until: Option<Instant>,
    pub key_release: bool,
    pub update: UpdateState,
    pub binary_hash: Option<Res<String>>,
    pub started: Instant,
    pub show_secrets: bool,
    pub quit: bool,
    pub detail_width: usize,
    pub detail_wide: bool,
    pub overview_scroll: u16,
}

impl App {
    pub fn new(
        cfg: Config,
        profile: String,
        key: Option<String>,
        key_from_env: bool,
        tx: UnboundedSender<Msg>,
    ) -> Self {
        let base_url = cfg.base_url.clone().unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
        let mut app = Self {
            client: None,
            tx,
            cfg,
            profile,
            key_from_env,
            base_url,
            section: Section::Overview,
            focus: Focus::Sidebar,
            sel: HashMap::new(),
            filter: String::new(),
            filter_input: false,
            data: Data::default(),
            extra: HashMap::new(),
            records: HashMap::new(),
            messages: HashMap::new(),
            detail: None,
            overlay: None,
            log: VecDeque::new(),
            status: None,
            last_refresh: None,
            last_counters: None,
            fast_until: None,
            generation: 0,
            pending_info: None,
            steps: 0,
            catalog: Catalog::default(),
            invoices: Vec::new(),
            clip_clear_at: None,
            reveal_until: None,
            key_release: false,
            update: UpdateState::Idle,
            binary_hash: None,
            started: Instant::now(),
            show_secrets: false,
            quit: false,
            detail_width: 60,
            detail_wide: true,
            overview_scroll: 0,
        };
        match key {
            Some(k) => app.connect(&k),
            None => app.ask_api_key(true),
        }
        app
    }

    pub const fn theme(&self) -> Theme {
        self.cfg.theme
    }

    pub fn revealing(&self) -> bool {
        self.reveal_until.is_some_and(|t| Instant::now() < t)
    }

    pub fn hiding(&self) -> bool {
        self.cfg.streamer_mode && !self.revealing()
    }

    pub fn mask(&self, s: &str) -> String {
        if self.hiding() { util::blur(s) } else { s.to_string() }
    }

    pub fn toggle_streamer(&mut self) {
        self.cfg.streamer_mode = !self.cfg.streamer_mode;
        self.save_config();
    }

    pub fn spinner(&self) -> char {
        const FRAMES: [char; 6] = ['◜', '◠', '◝', '◞', '◡', '◟'];
        FRAMES[(self.started.elapsed().as_millis() / 120) as usize % FRAMES.len()]
    }

    pub fn log(&mut self, level: Level, text: impl Into<String>) {
        let text = text.into();
        self.status = Some((text.clone(), level, Instant::now()));
        self.log_quiet(level, text);
    }

    pub fn log_quiet(&mut self, level: Level, text: impl Into<String>) {
        self.log.push_back(LogEntry { at: Local::now(), level, text: text.into() });
        while self.log.len() > 200 {
            self.log.pop_front();
        }
    }

    fn report<T>(&mut self, what: &str, r: &Res<T>, visible: bool) {
        if let Err(err) = r {
            let text = format!("{what}: {err}");
            if visible { self.log(Level::Error, text) } else { self.log_quiet(Level::Error, text) }
        }
    }

    pub fn connect(&mut self, key: &str) {
        match Client::new(&self.base_url, key) {
            Ok(c) => {
                self.client = Some(c);
                self.generation += 1;
                self.data = Data::default();
                self.extra.clear();
                self.records.clear();
                self.messages.clear();
                self.detail = None;
                self.invoices.clear();
                self.pending_info = None;
                self.catalog = Catalog::default();
                self.spawn(|c| async move {
                    c.load_error_texts().await;
                    Msg::Redraw
                });
                self.refresh_all();
            }
            Err(err) => self.log(Level::Error, err.to_string()),
        }
    }

    pub fn ask_api_key(&mut self, first_run: bool) {
        self.overlay = Some(Overlay::Form(actions::api_key_form(self, first_run)));
    }

    pub fn spawn<F, Fut>(&self, f: F)
    where
        F: FnOnce(Client) -> Fut + Send + 'static,
        Fut: Future<Output = Msg> + Send + 'static,
    {
        let Some(c) = self.client.clone() else { return };
        let generation = self.generation;
        let fut = f(c);
        self.spawn_task(async move { Msg::Scoped(generation, Box::new(fut.await)) });
    }

    pub fn spawn_task(&self, fut: impl Future<Output = Msg> + Send + 'static) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(fut.await);
        });
    }

    pub fn fetch(&mut self, src: Source) {
        if self.client.is_none() || self.data.loading(src) {
            return;
        }
        *self.data.state(src).0 = true;
        self.spawn(move |c| async move { Msg::Loaded(src, src.fetch(c).await) });
    }

    fn visible_sources(&self) -> Vec<Source> {
        let mut v = vec![Source::Account];
        v.extend_from_slice(self.section.sources());
        v
    }

    fn is_visible(&self, src: Source) -> bool {
        src == Source::Account || self.section.sources().contains(&src)
    }

    fn refresh_active(&mut self, full_detail: bool) {
        self.last_refresh = Some(Instant::now());
        for src in self.visible_sources() {
            self.fetch(src);
        }
        if let Some(kind) = self.detail.as_ref().map(|d| d.kind) {
            self.reload_detail(kind, full_detail);
        }
    }

    fn refresh_counters(&mut self) {
        self.last_counters = Some(Instant::now());
        for src in Source::COUNTERS {
            self.fetch(src);
        }
        if self.data.service_types.data.is_none() {
            self.fetch(Source::ServiceTypes);
        }
        self.fetch(Source::Alerts);
    }

    pub fn refresh_all(&mut self) {
        if self.client.is_none() {
            self.log(Level::Warn, "No API key: add one in Settings");
            return;
        }
        self.refresh_active(true);
        self.refresh_counters();
    }

    fn load_stale(&mut self) {
        let max_age = Duration::from_secs(self.cfg.refresh_secs.max(FAST_SECS));
        for src in self.section.sources() {
            if self.data.stale(*src, max_age) {
                self.fetch(*src);
            }
        }
    }

    pub fn reload_detail(&mut self, kind: DetailKind, full: bool) {
        match kind {
            DetailKind::Service(id) => self.load_service(id, full),
            DetailKind::Domain(id) => {
                if self.data.nameservers.data.is_none() {
                    self.fetch(Source::Nameservers);
                }
                if self.data.record_types.data.is_none() {
                    self.fetch(Source::RecordTypes);
                }
                self.records.entry(id).or_default().start();
                self.spawn(move |c| async move { Msg::Records(id, e(c.records(id).await)) });
            }
            DetailKind::Ticket(id) => {
                self.messages.entry(id).or_default().start();
                self.spawn(move |c| async move { Msg::Messages(id, e(c.ticket_messages(id).await)) });
            }
            DetailKind::SshKey(_) | DetailKind::ApiKey(_) | DetailKind::Session(_) => {}
        }
    }

    fn load_service(&mut self, id: i64, full: bool) {
        let s = self.find_service(id);
        let (backups, ip, charts) = s.map_or((true, true, true), |s| (s.can("backups"), s.can("ip"), s.can("charts")));
        self.extra.entry(id).or_default().full.start();
        self.spawn(move |c| async move { Msg::ServiceFull(id, e(c.service(id).await)) });
        if !full {
            return;
        }
        self.extra.entry(id).or_default().price.start();
        self.spawn(move |c| async move { Msg::Breakdown(id, e(c.price_breakdown(id).await)) });
        if backups {
            self.extra.entry(id).or_default().backups.start();
            self.spawn(move |c| async move { Msg::Backups(id, e(c.backups(id).await)) });
        }
        if ip {
            self.extra.entry(id).or_default().ipv4.start();
            self.spawn(move |c| async move { Msg::Ipv4(id, e(c.ipv4(id).await)) });
            self.extra.entry(id).or_default().ipv6.start();
            self.spawn(move |c| async move { Msg::Ipv6(id, e(c.ipv6(id).await)) });
        }
        if charts && self.extra.get(&id).is_none_or(|x| x.stats_pending == 0) {
            const STATS: [&str; 2] = ["cpu_usage", "memory_usage"];
            self.extra.entry(id).or_default().stats_pending = STATS.len() as u8;
            for stat in STATS {
                self.spawn(move |c| async move { Msg::Stats(id, stat, e(c.stats(id, stat).await)) });
            }
        }
    }

    pub fn has_running_tasks(&self) -> bool {
        self.data.services.list().iter().any(Service::task_running)
    }

    fn fast(&self) -> bool {
        self.fast_until.is_some_and(|t| Instant::now() < t)
            || self.data.services.list().iter().any(|s| s.active_task().is_some())
    }

    pub fn on_tick(&mut self) {
        if self.overlay.is_none()
            && let Some(info) = self.pending_info.take()
        {
            self.overlay = Some(Overlay::Info(info));
        }
        pay::poll_invoices(self);
        if self.status.as_ref().is_some_and(|(_, _, at)| at.elapsed() > Duration::from_secs(STATUS_SECS)) {
            self.status = None;
        }
        if self.clip_clear_at.is_some_and(|t| Instant::now() >= t) {
            self.clip_clear_at = None;
            if clipboard::copy("").is_ok() {
                self.log_quiet(Level::Info, "clipboard cleared");
            }
        }
        let fast = self.fast();
        if self.client.is_none() || (self.cfg.refresh_secs == 0 && !fast) {
            return;
        }
        let every = Duration::from_secs(if fast { FAST_SECS } else { self.cfg.refresh_secs.max(FAST_SECS) });
        if self.last_refresh.is_none_or(|t| t.elapsed() >= every) {
            if fast {
                self.fetch(Source::Services);
            }
            self.refresh_active(fast);
        }
        let counters = Duration::from_secs(self.cfg.refresh_secs.saturating_mul(4).max(COUNTERS_MIN_SECS));
        if self.cfg.refresh_secs > 0 && self.last_counters.is_none_or(|t| t.elapsed() >= counters) {
            self.refresh_counters();
        }
    }

    pub fn clipboard_left(&self) -> Option<u64> {
        self.clip_clear_at.map(|t| t.saturating_duration_since(Instant::now()).as_secs() + 1)
    }

    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Key(k) => super::keys::on_key(self, k),
            Msg::Paste(s) => super::keys::on_paste(self, &s),
            Msg::Redraw => {}
            Msg::Scoped(generation, msg) => {
                if generation == self.generation {
                    self.handle(*msg);
                }
            }
            Msg::Loaded(src, r) => {
                let visible = self.is_visible(src);
                self.report(src.label(), &r, visible);
                self.data.apply(src, r);
                if src == Source::Services {
                    self.fix_section();
                }
            }
            Msg::ServiceFull(id, r) => {
                let visible = self.detail.as_ref().is_some_and(|d| d.kind == DetailKind::Service(id));
                self.report("service", &r, visible);
                self.extra.entry(id).or_default().full.set(r);
            }
            Msg::Backups(id, r) => self.extra.entry(id).or_default().backups.set(r),
            Msg::Ipv4(id, r) => self.extra.entry(id).or_default().ipv4.set(r),
            Msg::Ipv6(id, r) => self.extra.entry(id).or_default().ipv6.set(r),
            Msg::Breakdown(id, r) => self.extra.entry(id).or_default().price.set(r),
            Msg::Stats(id, stat, r) => {
                let x = self.extra.entry(id).or_default();
                x.stats_pending = x.stats_pending.saturating_sub(1);
                if let Ok(v) = r {
                    x.stats.insert(stat, v);
                }
            }
            Msg::Records(id, r) => {
                self.report("DNS records", &r, true);
                self.records.entry(id).or_default().set(r);
            }
            Msg::Messages(id, r) => {
                self.report("ticket messages", &r, true);
                self.messages.entry(id).or_default().set(r);
            }
            Msg::ReinstallData(id, r) => {
                if self.take_loading(Wait::Reinstall(id)) {
                    match r {
                        Ok((os, recipes)) => actions::open_reinstall_form(self, id, os, recipes),
                        Err(err) => self.log(Level::Error, format!("OS list: {err}")),
                    }
                }
            }
            Msg::Prices(id, r) => {
                if self.take_loading(Wait::Prices(id)) {
                    let prices = r.unwrap_or_else(|err| {
                        self.log(Level::Warn, format!("prices: {err}"));
                        Vec::new()
                    });
                    actions::open_prolong_form(self, id, prices);
                }
            }
            Msg::Categories(service, r) => {
                if self.take_loading(Wait::Categories) {
                    let categories = r.unwrap_or_else(|err| {
                        self.log_quiet(Level::Warn, format!("ticket categories: {err}"));
                        Vec::new()
                    });
                    actions::open_ticket_form(self, service, categories);
                }
            }
            Msg::BackupsPrice(id, r) => {
                if self.take_loading(Wait::BackupsPrice(id)) {
                    let price = r.unwrap_or_else(|err| {
                        self.log(Level::Warn, format!("backup price: {err}"));
                        None
                    });
                    actions::confirm_backups_on(self, id, price);
                }
            }
            Msg::Step(n, r) => {
                if self.take_loading(Wait::Step(n)) {
                    pay::on_step(self, *r);
                }
            }
            Msg::Invoice(id, r) => pay::on_invoice(self, id, r),
            Msg::OpDone { label, result, after } => actions::op_done(self, label, result, after),
            Msg::Update(u) => self.on_update(u),
        }
    }

    fn take_loading(&mut self, wait: Wait) -> bool {
        let loading = matches!(self.overlay, Some(Overlay::Loading(_, w)) if w == wait);
        if loading {
            self.overlay = None;
        }
        loading
    }

    fn fix_section(&mut self) {
        if let Section::Services(Some(t)) = &self.section
            && t == util::OTHER
            && self.data.services.data.is_some()
            && !self.data.services.list().iter().any(|s| self.category(s) == util::OTHER)
        {
            self.section = Section::Services(None);
        }
    }

    pub fn check_update(&mut self) {
        if self.update == UpdateState::Checking {
            return;
        }
        self.update = UpdateState::Checking;
        self.spawn_task(async {
            let r = async { Updater::from_env()?.latest().await }.await;
            Msg::Update(UpdateMsg::Checked(r.map_err(|e| format!("{e:#}"))))
        });
    }

    pub fn copy_build_command(&mut self) {
        let UpdateState::Available(rel) = &self.update else { return };
        let cmd = rel.build_command();
        let tag = rel.tag_name.clone();
        match crate::clipboard::copy(&cmd) {
            Ok(()) => self.log(Level::Ok, format!("{tag} — build command copied")),
            Err(e) => self.log(Level::Error, format!("clipboard: {e}")),
        }
    }

    pub fn hash_binary(&mut self) {
        self.spawn_task(async {
            let r = tokio::task::spawn_blocking(|| {
                let exe = std::env::current_exe()?;
                version::file_sha256(&exe)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()));
            Msg::Update(UpdateMsg::BinaryHash(r))
        });
    }

    fn on_update(&mut self, u: UpdateMsg) {
        match u {
            UpdateMsg::Checked(Ok(rel)) if rel.is_newer_than(version::current()) => {
                self.log_quiet(Level::Info, format!("update available {}", rel.tag_name));
                self.update = UpdateState::Available(rel);
            }
            UpdateMsg::Checked(Ok(rel)) => self.update = UpdateState::Latest(rel.tag_name),
            UpdateMsg::Checked(Err(err)) => {
                self.log_quiet(Level::Warn, format!("update check: {err}"));
                self.update = UpdateState::Failed(err);
            }
            UpdateMsg::BinaryHash(r) => self.binary_hash = Some(r),
        }
    }

    pub fn notices(&self, slots: &[&str]) -> Vec<&SystemAlert> {
        self.data.alerts.list().iter().filter(|a| a.in_any(slots)).collect()
    }

    pub fn find_service(&self, id: i64) -> Option<&Service> {
        self.data.services.list().iter().find(|s| s.id == id)
    }

    pub fn service_view(&self, id: i64) -> Option<&Service> {
        let listed = self.find_service(id);
        let full = self.extra.get(&id).map(|x| &x.full).filter(|f| f.data.is_some());
        match full {
            Some(f) if listed.is_none() || f.at >= self.data.services.at => f.data.as_ref(),
            _ => listed,
        }
    }

    pub fn service_name(&self, id: i64) -> String {
        self.service_view(id).map_or_else(|| format!("#{id}"), Service::title)
    }

    pub fn currency(&self) -> String {
        self.data.account.data.as_ref().map(|a| a.currency_code().to_string()).unwrap_or_default()
    }

    pub fn category(&self, s: &Service) -> &'static str {
        let api = self.data.service_types.list().iter().find(|t| t.slug == s.type_slug);
        let product = s.product.as_ref().map(|p| p.type_name.as_str()).unwrap_or_default();
        let text = format!(
            "{} {product} {} {}",
            s.type_slug,
            api.map(|t| t.name.as_str()).unwrap_or_default(),
            api.map(ServiceType::label).unwrap_or_default()
        );
        util::service_category(&text)
    }

    pub fn nav_sections(&self) -> Vec<Section> {
        let mut v = vec![Section::Overview, Section::Services(None)];
        v.extend(util::SERVICE_CATEGORIES.iter().map(|(k, _)| Section::Services(Some((*k).to_string()))));
        if self.data.services.list().iter().any(|s| self.category(s) == util::OTHER) {
            v.push(Section::Services(Some(util::OTHER.to_string())));
        }
        v.extend(DomainKind::ALL.map(Section::Domains));
        v.extend([
            Section::Finance,
            Section::Bonuses,
            Section::Referral,
            Section::Tickets,
            Section::Notifications,
            Section::SshKeys,
            Section::ApiKeys,
            Section::Sessions,
            Section::Settings,
        ]);
        v
    }

    pub fn set_section(&mut self, s: Section) {
        if self.section != s {
            self.section = s;
            self.filter.clear();
            self.filter_input = false;
            self.detail = None;
            self.load_stale();
        }
    }

    pub fn matches(&self, fields: &[&str]) -> bool {
        if self.filter.is_empty() {
            return true;
        }
        let q = self.filter.to_lowercase();
        fields.iter().any(|f| f.to_lowercase().contains(&q))
    }

    pub fn purchased_domains(&self) -> Vec<&Service> {
        self.data
            .services
            .list()
            .iter()
            .filter(|s| self.category(s) == util::DOMAIN && self.matches(&[&s.name, &s.id.to_string()]))
            .collect()
    }

    pub fn services_in(&self, sec: &Section) -> Vec<&Service> {
        let mut list = self
            .data
            .services
            .list()
            .iter()
            .filter(|s| match sec {
                Section::Services(Some(c)) => self.category(s) == c,
                _ => self.category(s) != util::DOMAIN,
            })
            .filter(|s| self.matches(&[&s.name, &s.ip, &s.product_title(), &s.id.to_string(), &s.type_name()]))
            .collect::<Vec<_>>();
        if matches!(sec, Section::Services(None)) {
            list.sort_by_key(|s| util::category_rank(self.category(s)));
        }
        list
    }

    pub fn ticket_rows(&self) -> Vec<(&TicketItem, TicketState)> {
        let Some(t) = &self.data.tickets.data else { return Vec::new() };
        t.all().filter(|(x, _)| self.matches(&[&x.name, &x.id.to_string()])).collect()
    }

    pub fn find_ticket(&self, id: i64) -> Option<(&TicketItem, TicketState)> {
        self.data.tickets.data.as_ref()?.all().find(|(x, _)| x.id == id)
    }

    pub fn items(&self) -> Vec<Item> {
        fn ids<T>(list: &[T], keep: impl Fn(&T) -> bool, item: impl Fn(&T) -> Item) -> Vec<Item> {
            list.iter().filter(|x| keep(x)).map(item).collect()
        }
        let d = &self.data;
        match &self.section {
            Section::Overview => {
                ids(d.expiring.list(), |x| self.matches(&[&x.service_name, &x.ip]), |x| Item::Service(x.id))
            }
            sec @ Section::Services(_) => self.services_in(sec).iter().map(|s| Item::Service(s.id)).collect(),
            Section::Domains(DomainKind::All) => {
                let mut v: Vec<Item> = self.purchased_domains().iter().map(|s| Item::Service(s.id)).collect();
                v.extend(ids(d.domains.list(), |x| self.matches(&[&x.name]), |x| Item::Domain(x.id)));
                v
            }
            Section::Domains(DomainKind::Purchased) => {
                self.purchased_domains().iter().map(|s| Item::Service(s.id)).collect()
            }
            Section::Domains(DomainKind::Added) => {
                ids(d.domains.list(), |x| self.matches(&[&x.name]), |x| Item::Domain(x.id))
            }
            Section::SshKeys => {
                ids(d.ssh_keys.list(), |x| self.matches(&[&x.name, &x.public_key]), |x| Item::SshKey(x.id))
            }
            Section::Finance => ids(
                d.transactions.list(),
                |x| self.matches(&[util::transaction_type(&x.kind), &x.id.to_string()]),
                |x| Item::Transaction(x.id),
            ),
            Section::Tickets => self.ticket_rows().iter().map(|(t, _)| Item::Ticket(t.id)).collect(),
            Section::Notifications => {
                ids(d.notifications.list(), |x| self.matches(&[&x.text]), |x| Item::Notification(x.id))
            }
            Section::ApiKeys => ids(d.api_keys.list(), |x| self.matches(&[&x.name]), |x| Item::ApiKey(x.id)),
            Section::Sessions => ids(d.sessions.list(), |x| self.matches(&[&x.ip, &x.agent]), |x| Item::Session(x.id)),
            Section::Referral => d
                .referral
                .data
                .as_ref()
                .map(|r| {
                    r.history
                        .iter()
                        .filter(|x| self.matches(&[&x.email, &x.action]))
                        .map(|x| Item::Referral(x.id))
                        .collect()
                })
                .unwrap_or_default(),
            Section::Bonuses => {
                ids(d.bonuses.list(), |x| self.matches(&[&util::bonus_title(&x.type_slug)]), |x| Item::Bonus(x.id))
            }
            Section::Settings => Setting::ALL.iter().map(|s| Item::Setting(*s)).collect(),
        }
    }

    pub fn selected_in(&self, n: usize) -> usize {
        self.sel.get(&self.section).copied().unwrap_or(0).min(n.saturating_sub(1))
    }

    pub fn set_selected(&mut self, i: usize) {
        self.sel.insert(self.section.clone(), i);
    }

    pub fn selected_item(&self) -> Option<Item> {
        let items = self.items();
        items.get(self.selected_in(items.len())).copied()
    }

    pub fn open_detail(&mut self, kind: DetailKind) {
        self.detail = Some(Detail { kind, cursor: 0, scroll: 0, title: String::new(), actions_open: false });
        self.focus = Focus::Detail;
        self.reload_detail(kind, true);
        if let DetailKind::Ticket(id) = kind
            && self.find_ticket(id).is_some_and(|(t, _)| t.unread_count > 0)
        {
            self.spawn(move |c| async move {
                let _ = c.ticket_read(id).await;
                Msg::Loaded(Source::Tickets, Source::Tickets.fetch(c).await)
            });
        }
    }

    pub fn close_detail(&mut self) {
        self.detail = None;
        self.focus = Focus::Content;
    }

    pub fn save_config(&mut self) {
        if let Err(err) = self.cfg.save() {
            self.log(Level::Error, format!("failed to save config: {err:#}"));
        }
    }

    pub fn set_theme(&mut self, t: Theme) {
        self.cfg.theme = t;
        self.save_config();
    }

    pub fn cycle_keys(&mut self) {
        self.cfg.keys = self.cfg.keys.next();
        self.save_config();
    }

    pub fn switch_profile(&mut self, name: &str) {
        let Some(key) = self.cfg.api_key(name) else {
            self.log(Level::Warn, format!("no key in profile {name}"));
            return;
        };
        self.profile = name.to_string();
        self.key_from_env = false;
        self.cfg.active_profile = Some(name.to_string());
        self.save_config();
        self.connect(&key);
        self.log(Level::Info, format!("profile: {name}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matching() {
        assert!(fuzzy("restart web-1", "rsw1"));
        assert!(fuzzy("restart web-1", "rst w1"));
        assert!(!fuzzy("restart", "xyz"));
        assert!(fuzzy("anything", ""));
    }

    #[test]
    fn section_sources() {
        assert!(Section::Settings.sources().is_empty());
        assert_eq!(Section::Finance.sources(), &[Source::Transactions, Source::Limits, Source::Autopay]);
        assert!(Section::Overview.sources().contains(&Source::Expiring));
    }

    #[test]
    fn slot_lifecycle() {
        let mut s: Slot<Vec<i32>> = Slot::default();
        assert!(s.list().is_empty());
        s.start();
        assert!(s.loading);
        s.set(Ok(vec![1]));
        assert_eq!(s.list(), &[1]);
        assert!(s.at.is_some() && !s.loading);
        s.set(Err("boom".into()));
        assert_eq!(s.list(), &[1]);
        assert_eq!(s.error.as_deref(), Some("boom"));
        let mut d = Data::default();
        assert!(d.stale(Source::Sessions, Duration::from_secs(60)));
        d.apply(Source::Sessions, Ok(Loaded::Sessions(Vec::new())));
        assert!(!d.stale(Source::Sessions, Duration::from_secs(60)));
        assert!(d.stale(Source::Sessions, Duration::ZERO));
        d.apply(Source::ApiKeys, Err("x".into()));
        assert_eq!(d.api_keys.error.as_deref(), Some("x"));
        assert!(d.stale(Source::ApiKeys, Duration::from_secs(60)));
    }
}
