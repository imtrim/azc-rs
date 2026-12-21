use serde::Deserialize;
use serde_json::Value;

use super::de;

#[derive(Debug, Clone, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct ListResp<T> {
    #[serde(default = "Vec::new", deserialize_with = "de::vec")]
    pub items: Vec<T>,
    #[serde(default, deserialize_with = "de::i")]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    pub payload: Value,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::s")]
    pub email: String,
    #[serde(deserialize_with = "de::money")]
    pub balance: f64,
    #[serde(deserialize_with = "de::money")]
    pub bonus_balance: f64,
    #[serde(deserialize_with = "de::money")]
    pub withdraw_balance: f64,
    #[serde(deserialize_with = "de::s")]
    pub bonus_state: String,
    #[serde(deserialize_with = "de::s")]
    pub currency: String,
    #[serde(deserialize_with = "de::b")]
    pub tfa_enabled: bool,
    pub tfa: Option<String>,
    pub profile: Option<AccountProfile>,
    pub interface: Option<AccountInterface>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AccountProfile {
    #[serde(deserialize_with = "de::s")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AccountInterface {
    #[serde(deserialize_with = "de::s")]
    pub currency: String,
}

impl Account {
    pub fn currency_code(&self) -> &str {
        if self.currency.is_empty() {
            self.interface.as_ref().map_or("", |i| i.currency.as_str())
        } else {
            &self.currency
        }
    }

    pub fn spendable(&self) -> f64 {
        if self.balance < 0.0 || self.bonus_state == "locked" {
            self.balance
        } else {
            self.balance + self.bonus_balance
        }
    }

    pub fn support_pin(&self) -> Option<String> {
        self.payload.get("supportPIN").map(de::value_to_string).filter(|s| !s.is_empty())
    }

    pub fn profile_name(&self) -> &str {
        self.profile.as_ref().map_or("", |p| p.name.trim())
    }

    pub fn display_name(&self) -> String {
        let name = self.profile.as_ref().map(|p| p.name.trim()).unwrap_or_default();
        if name.is_empty() { self.email.clone() } else { name.to_string() }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Service {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub ip: String,
    #[serde(deserialize_with = "de::money")]
    pub price: f64,
    #[serde(deserialize_with = "de::s")]
    pub payment_term: String,
    #[serde(deserialize_with = "de::b")]
    pub auto_prolong: bool,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::s")]
    pub expires_at: String,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::s")]
    pub type_slug: String,
    #[serde(deserialize_with = "de::s")]
    pub product_name: String,
    pub product: Option<Product>,
    #[serde(deserialize_with = "de::os")]
    pub location_code: Option<String>,
    pub current_task: Option<Task>,
    pub abuse: Option<Value>,
    pub capabilities: Value,
    #[serde(deserialize_with = "de::os")]
    pub under_incident: Option<String>,
    pub ipv6: Value,
    pub parameters: Value,
    pub secure_parameters: Value,
    pub backups: Option<bool>,
    pub schedule: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Product {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::i")]
    pub group_id: i64,
    #[serde(deserialize_with = "de::oi")]
    pub order: Option<i64>,
    #[serde(deserialize_with = "de::s")]
    pub type_slug: String,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub type_name: String,
    pub parameters: Value,
    pub full_payload: Value,
    pub payload: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Task {
    #[serde(deserialize_with = "de::s")]
    pub slug: String,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
}

impl Task {
    pub fn is_active(&self) -> bool {
        matches!(self.status.as_str(), "queued" | "running" | "wait_child")
    }

    pub fn title(&self) -> &str {
        if self.name.is_empty() { &self.slug } else { &self.name }
    }
}

pub const RESOURCE_KEYS: [&str; 4] = ["cpu", "ram", "rom", "net"];

impl Service {
    pub fn kind(&self) -> &'static str {
        let product = self.product.as_ref().map(|p| p.type_name.as_str()).unwrap_or_default();
        crate::util::service_category(&format!("{} {product}", self.type_slug))
    }

    pub fn slug(&self) -> &str {
        match &self.product {
            Some(p) if !p.type_slug.is_empty() => &p.type_slug,
            _ => &self.type_slug,
        }
    }

    pub fn nameservers(&self) -> Vec<String> {
        match self.parameters.get("ns") {
            Some(Value::Array(a)) => a.iter().map(de::value_to_string).filter(|s| !s.is_empty()).collect(),
            Some(Value::String(s)) => s.split([',', ' ']).filter(|x| !x.is_empty()).map(str::to_string).collect(),
            _ => Vec::new(),
        }
    }

    pub fn caps(&self) -> Vec<String> {
        match &self.capabilities {
            Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            Value::String(s) if !s.is_empty() => vec![s.clone()],
            _ => Vec::new(),
        }
    }

    pub fn can(&self, cap: &str) -> bool {
        let caps = self.caps();
        caps.is_empty() || caps.iter().any(|c| c == cap)
    }

    pub fn title(&self) -> String {
        if self.name.is_empty() { format!("#{}", self.id) } else { self.name.clone() }
    }

    pub fn type_name(&self) -> String {
        let name = self.product.as_ref().map(|p| p.type_name.as_str()).unwrap_or_default();
        crate::util::type_label(&self.type_slug, name)
    }

    pub fn product_title(&self) -> String {
        if self.product_name.is_empty() {
            self.product.as_ref().map(|p| p.name.clone()).unwrap_or_default()
        } else {
            self.product_name.clone()
        }
    }

    pub fn active_task(&self) -> Option<&Task> {
        self.current_task.as_ref().filter(|t| t.is_active())
    }

    pub fn task_running(&self) -> bool {
        self.status == "activation_wait" || self.active_task().is_some()
    }

    pub fn abuse_text(&self) -> Option<String> {
        let a = self.abuse.as_ref()?.as_object()?;
        let field = |k: &str| a.get(k).map(de::value_to_string).unwrap_or_default();
        let status = field("status");
        if status.is_empty() || status == "stopped" {
            return None;
        }
        let parts: Vec<String> =
            [status, field("restriction"), field("title")].into_iter().filter(|s| !s.is_empty()).collect();
        Some(parts.join(" · "))
    }

    pub fn ipv6_list(&self) -> Vec<String> {
        let Value::Array(a) = &self.ipv6 else { return Vec::new() };
        a.iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Object(o) => {
                    let value = o.get("value").map(de::value_to_string).filter(|s| !s.is_empty())?;
                    let prefix = o.get("prefix").map(de::value_to_string).unwrap_or_default();
                    Some(if prefix.is_empty() { value } else { format!("{value}/{prefix}") })
                }
                _ => None,
            })
            .collect()
    }

    pub fn resources(&self) -> Vec<(&'static str, String)> {
        let product: Vec<&Value> =
            self.product.as_ref().map(|p| vec![&p.parameters, &p.full_payload, &p.payload]).unwrap_or_default();
        RESOURCE_KEYS
            .iter()
            .filter_map(|key| {
                find_key(&self.parameters, key)
                    .or_else(|| product.iter().find_map(|p| find_key(p, key)))
                    .map(|v| (*key, de::value_to_string(v)))
                    .filter(|(_, v)| !v.is_empty())
            })
            .collect()
    }
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(o) => o
            .get(key)
            .filter(|x| !x.is_object() && !x.is_array() && !x.is_null())
            .or_else(|| o.values().find_map(|x| find_key(x, key))),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Expiring {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub service_name: String,
    #[serde(deserialize_with = "de::money")]
    pub price: f64,
    #[serde(deserialize_with = "de::s")]
    pub payment_term: String,
    #[serde(deserialize_with = "de::s")]
    pub expires_at: String,
    #[serde(deserialize_with = "de::s")]
    pub ip: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Backup {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::of")]
    pub size: Option<f64>,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ipv4 {
    #[serde(deserialize_with = "de::s")]
    pub key: String,
    #[serde(deserialize_with = "de::s")]
    pub value: String,
    #[serde(deserialize_with = "de::s")]
    pub gateway: String,
    #[serde(deserialize_with = "de::s")]
    pub mask: String,
    #[serde(deserialize_with = "de::s")]
    pub domain: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PriceBreakdown {
    #[serde(deserialize_with = "de::money")]
    pub total_price: f64,
    #[serde(deserialize_with = "de::money")]
    pub prolong_price: f64,
    #[serde(deserialize_with = "de::money")]
    pub discount: f64,
    #[serde(deserialize_with = "de::vec")]
    pub items: Vec<PriceItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PriceItem {
    #[serde(deserialize_with = "de::s")]
    pub slug: String,
    #[serde(deserialize_with = "de::money")]
    pub price: f64,
    #[serde(deserialize_with = "de::of")]
    pub count: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServiceLimit {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::vs")]
    pub payment_terms: Vec<String>,
    #[serde(deserialize_with = "de::i")]
    pub available: i64,
    #[serde(deserialize_with = "de::i")]
    pub used: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReferralProgram {
    #[serde(deserialize_with = "de::s")]
    pub code: String,
    #[serde(deserialize_with = "de::of")]
    pub percent: Option<f64>,
    #[serde(deserialize_with = "de::money")]
    pub monthly_earned: f64,
    pub total: ReferralTotal,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReferralTotal {
    #[serde(deserialize_with = "de::i")]
    pub registrations: i64,
    #[serde(deserialize_with = "de::i")]
    pub active_referrals: i64,
    #[serde(deserialize_with = "de::money")]
    pub earned: f64,
    #[serde(deserialize_with = "de::money")]
    pub pending_reward: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReferralOp {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub action: String,
    #[serde(deserialize_with = "de::s")]
    pub target_id: String,
    #[serde(deserialize_with = "de::money")]
    pub earned: f64,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::s")]
    pub email: String,
}

#[derive(Debug, Clone, Default)]
pub struct Referral {
    pub program: ReferralProgram,
    pub tiers: Vec<(f64, f64)>,
    pub daily: Vec<f64>,
    pub history: Vec<ReferralOp>,
    pub withdrawals: Vec<super::billing::Withdrawal>,
}

impl Referral {
    pub fn link(&self, host: &str) -> Option<String> {
        (!self.program.code.is_empty()).then(|| format!("https://{host}/?ref={}", self.program.code))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RecordType {
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub description: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bonus {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub type_slug: String,
    #[serde(deserialize_with = "de::of")]
    pub duration: Option<f64>,
    #[serde(deserialize_with = "de::os")]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "de::b")]
    pub is_activated: bool,
    #[serde(deserialize_with = "de::b")]
    pub is_expired: bool,
    pub payload: Value,
}

impl Bonus {
    pub fn can_activate(&self) -> bool {
        !self.is_activated && !self.is_expired
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemAlert {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::vs")]
    pub slots: Vec<String>,
    #[serde(deserialize_with = "de::s")]
    pub title: String,
    #[serde(deserialize_with = "de::s")]
    pub body: String,
    pub metadata: Value,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
}

impl SystemAlert {
    pub fn is_notice(&self) -> bool {
        let real = |s: &str| !s.trim().is_empty() && s.trim() != "nodata";
        (real(&self.title) || real(&self.body)) && self.metadata.get("advertisement").is_none_or(Value::is_null)
    }

    pub fn in_any(&self, slots: &[&str]) -> bool {
        self.slots.iter().any(|s| slots.contains(&s.as_str()))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ipv6 {
    #[serde(deserialize_with = "de::s")]
    pub value: String,
    #[serde(deserialize_with = "de::s")]
    pub prefix: String,
    #[serde(deserialize_with = "de::s")]
    pub gateway: String,
    #[serde(deserialize_with = "de::vs")]
    pub ips: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Vnc {
    #[serde(deserialize_with = "de::s")]
    pub address: String,
    #[serde(deserialize_with = "de::s")]
    pub password: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into() }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SshKey {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub public_key: String,
    #[serde(deserialize_with = "de::b")]
    pub auto_assign: bool,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Domain {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::os")]
    pub status_reason: Option<String>,
    #[serde(deserialize_with = "de::os")]
    pub verification_token: Option<String>,
    #[serde(deserialize_with = "de::vs")]
    pub observed_nameservers: Vec<String>,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DnsRecord {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(rename = "type", deserialize_with = "de::s")]
    pub kind: String,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub content: String,
    #[serde(deserialize_with = "de::i")]
    pub ttl: i64,
    #[serde(deserialize_with = "de::oi")]
    pub priority: Option<i64>,
    #[serde(deserialize_with = "de::oi")]
    pub weight: Option<i64>,
    #[serde(deserialize_with = "de::oi")]
    pub port: Option<i64>,
    #[serde(deserialize_with = "de::b")]
    pub is_enabled: bool,
    #[serde(deserialize_with = "de::os")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Transaction {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::money")]
    pub amount: f64,
    #[serde(deserialize_with = "de::money")]
    pub bonus_amount: f64,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::s")]
    pub performed_at: String,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(rename = "type", deserialize_with = "de::s")]
    pub kind: String,
    #[serde(deserialize_with = "de::oi")]
    pub service_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tickets {
    #[serde(deserialize_with = "de::vec")]
    pub open: Vec<TicketItem>,
    #[serde(deserialize_with = "de::vec")]
    pub closed: Vec<TicketItem>,
    #[serde(deserialize_with = "de::vec")]
    pub solved: Vec<TicketItem>,
    #[serde(deserialize_with = "de::i")]
    pub total_unread: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketState {
    Open,
    Solved,
    Closed,
}

impl Tickets {
    pub fn all(&self) -> impl Iterator<Item = (&TicketItem, TicketState)> {
        self.open
            .iter()
            .map(|t| (t, TicketState::Open))
            .chain(self.solved.iter().map(|t| (t, TicketState::Solved)))
            .chain(self.closed.iter().map(|t| (t, TicketState::Closed)))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketItem {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::b")]
    pub is_abuse: bool,
    #[serde(deserialize_with = "de::i")]
    pub unread_count: i64,
    #[serde(deserialize_with = "de::oi")]
    pub service_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TicketMessage {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub reaction: String,
    #[serde(deserialize_with = "de::vec")]
    pub files: Vec<FileRef>,
    #[serde(deserialize_with = "de::s")]
    pub body: String,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::s")]
    pub role: String,
    pub author: Option<TicketAuthor>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FileRef {
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TicketAuthor {
    #[serde(deserialize_with = "de::s")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Notification {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub text: String,
    #[serde(deserialize_with = "de::b")]
    pub is_read: bool,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiKey {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::vs")]
    pub ips: Vec<String>,
    #[serde(deserialize_with = "de::b")]
    pub is_active: bool,
    #[serde(deserialize_with = "de::os")]
    pub last_used_at: Option<String>,
    #[serde(deserialize_with = "de::os")]
    pub last_ip: Option<String>,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ServiceType {
    #[serde(deserialize_with = "de::s")]
    pub slug: String,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(rename = "localedPayload")]
    pub localed: Value,
}

impl ServiceType {
    pub fn label(&self) -> String {
        let en = ["en", "name"]
            .iter()
            .zip(["name", "en"])
            .find_map(|(a, b)| self.localed.get(a)?.get(b)?.as_str().map(str::to_string))
            .unwrap_or_default();
        crate::util::type_label(&self.slug, if en.is_empty() { &self.name } else { &en })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiKeyCreated {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub token: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub agent: String,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::b")]
    pub is_current: bool,
    #[serde(deserialize_with = "de::s")]
    pub ip: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn service(v: Value) -> Service {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn service_tolerates_nulls_and_strings() {
        let s = service(json!({
            "id": "42", "name": null, "ip": "1.2.3.4", "price": "19950",
            "autoProlong": 1, "status": "active", "capabilities": ["ctl", "reinstall"],
            "currentTask": {"id": 7, "status": "running", "name": "Reinstall"},
            "product": {"id": 1, "name": "VIEs-1", "typeName": "VPS", "groupId": null},
            "locationCode": null
        }));
        assert_eq!(s.id, 42);
        assert_eq!(s.title(), "#42");
        assert!((s.price - 199.5).abs() < f64::EPSILON);
        assert!(s.auto_prolong);
        assert_eq!(s.caps(), vec!["ctl", "reinstall"]);
        assert!(s.can("ctl"));
        assert!(!s.can("backups"));
        assert!(s.task_running());
        assert_eq!(s.active_task().map(Task::title), Some("Reinstall"));
        assert_eq!(s.type_name(), "VPS");
        assert_eq!(s.product_title(), "VIEs-1");
        assert!(s.location_code.is_none());
    }

    #[test]
    fn service_fallbacks() {
        let s = service(
            json!({"id": 1, "name": "web", "typeSlug": "vps", "productName": "Custom", "capabilities": "rename"}),
        );
        assert_eq!(s.title(), "web");
        assert_eq!(s.type_name(), "VPS");
        assert_eq!(s.product_title(), "Custom");
        assert_eq!(s.caps(), vec!["rename"]);
        assert!(!s.task_running());
        let s = service(json!({"status": "activation_wait", "capabilities": null}));
        assert!(s.task_running());
        assert!(s.can("anything"));
        let s = service(json!({"currentTask": {"slug": "backup", "status": "success"}}));
        assert!(s.active_task().is_none());
        assert_eq!(s.current_task.as_ref().map(Task::title), Some("backup"));
    }

    #[test]
    fn resources_from_parameters_or_product() {
        let s = service(json!({
            "parameters": {"os": "ubuntu", "config": {"cpu": 2, "ram": 4}},
            "product": {"parameters": {"cpu": 1, "ram": 2, "rom": 60, "net": 1000}}
        }));
        assert_eq!(
            s.resources(),
            vec![("cpu", "2".into()), ("ram", "4".into()), ("rom", "60".into()), ("net", "1000".into())]
        );
        assert!(service(json!({})).resources().is_empty());
        let s = service(json!({"product": {"fullPayload": {"cpu": 4}, "payload": {"ram": 8}}}));
        assert_eq!(s.resources(), vec![("cpu", "4".into()), ("ram", "8".into())]);
    }

    #[test]
    fn money_is_in_minor_units() {
        let a: Account = serde_json::from_str(r#"{"balance": 626150, "bonusBalance": "1000"}"#).unwrap();
        assert!((a.balance - 6261.5).abs() < 1e-9);
        assert!((a.bonus_balance - 10.0).abs() < 1e-9);
        let t: Transaction = serde_json::from_str(r#"{"amount": -47400, "bonusAmount": 0}"#).unwrap();
        assert!((t.amount + 474.0).abs() < 1e-9);
        let e: Expiring = serde_json::from_str(r#"{"price": 199}"#).unwrap();
        assert!((e.price - 1.99).abs() < 1e-9);
    }

    #[test]
    fn account_currency_and_name() {
        let a: Account = serde_json::from_value(
            json!({"email": "a@b.c", "interface": {"currency": "EUR"}, "profile": {"name": " "}}),
        )
        .unwrap();
        assert_eq!(a.currency_code(), "EUR");
        assert_eq!(a.display_name(), "a@b.c");
        let a: Account = serde_json::from_value(json!({"currency": "RUB", "profile": {"name": "Ivan"}})).unwrap();
        assert_eq!(a.currency_code(), "RUB");
        assert_eq!(a.display_name(), "Ivan");
    }

    #[test]
    fn list_with_null_items() {
        let l: ListResp<SshKey> = serde_json::from_str(r#"{"items": null, "total": 0}"#).unwrap();
        assert!(l.items.is_empty());
    }

    #[test]
    fn ipv6_from_objects() {
        let s = service(json!({"ipv6": [{"value": "2a0e::1", "prefix": 64}, "2a0e::2", {"value": ""}, 5]}));
        assert_eq!(s.ipv6_list(), vec!["2a0e::1/64", "2a0e::2"]);
        assert!(service(json!({})).ipv6_list().is_empty());
    }

    #[test]
    fn abuse_text_only_when_active() {
        let s = service(json!({"abuse": {"status": "open", "restriction": "denyweb", "title": "spam"}}));
        assert_eq!(s.abuse_text().as_deref(), Some("open · denyweb · spam"));
        assert!(service(json!({"abuse": null})).abuse_text().is_none());
        assert!(service(json!({"abuse": {"status": "stopped"}})).abuse_text().is_none());
    }

    #[test]
    fn tickets_are_ordered() {
        let t: Tickets = serde_json::from_value(json!({
            "open": [{"id": 1}], "closed": [{"id": 3}], "solved": [{"id": 2}], "totalUnread": "4"
        }))
        .unwrap();
        let ids: Vec<(i64, TicketState)> = t.all().map(|(t, s)| (t.id, s)).collect();
        assert_eq!(ids, vec![(1, TicketState::Open), (2, TicketState::Solved), (3, TicketState::Closed)]);
        assert_eq!(t.total_unread, 4);
    }
}
