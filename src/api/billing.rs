use reqwest::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ApiError, Client, Result, de, decode, parse};

fn yes() -> bool {
    true
}

fn major(v: Option<&Value>) -> Option<f64> {
    v.and_then(de::value_to_f64).map(de::minor_to_major)
}

pub fn to_minor(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Plan {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub type_slug: String,
    #[serde(deserialize_with = "de::i")]
    pub group_id: i64,
    pub group: Value,
    #[serde(deserialize_with = "de::i")]
    pub order: i64,
    pub parameters: Value,
    pub full_payload: Value,
    pub payload: Value,
    pub prices: Value,
    #[serde(deserialize_with = "de::vs")]
    pub tags: Vec<String>,
    #[serde(default = "yes", deserialize_with = "de::b")]
    pub is_available: bool,
}

impl Plan {
    pub fn group(&self) -> i64 {
        if self.group_id != 0 { self.group_id } else { self.group.get("id").and_then(de::value_to_i64).unwrap_or(0) }
    }

    pub fn terms(&self) -> Vec<(String, f64)> {
        let mut v = parse::prices(self.prices.get("base").unwrap_or(&Value::Null));
        v.retain(|(_, p)| *p > 0.0);
        v
    }

    pub fn first_price(&self, term: &str) -> Option<f64> {
        major(self.prices.get("first").and_then(|f| f.get(term))).filter(|p| *p > 0.0)
    }

    pub fn specs(&self) -> Vec<(&'static str, String)> {
        ["cpu", "ram", "rom"]
            .into_iter()
            .filter_map(|k| {
                [&self.parameters, &self.full_payload, &self.payload]
                    .into_iter()
                    .find_map(|p| p.get(k).and_then(de::value_to_f64))
                    .map(|v| (k, v.to_string()))
            })
            .collect()
    }

    pub fn is_sold(&self) -> bool {
        self.is_available && !self.tags.iter().any(|t| t == "custom") && !self.terms().is_empty()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanGroup {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::i")]
    pub parent_id: i64,
    pub payload: Value,
    #[serde(default = "yes", deserialize_with = "de::b")]
    pub is_available: bool,
}

impl PlanGroup {
    fn is_open(&self) -> bool {
        self.is_available && !self.payload.get("isHide").and_then(Value::as_bool).unwrap_or(false)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub plans: Vec<Plan>,
    pub groups: Vec<PlanGroup>,
}

impl Catalog {
    pub fn group_name(&self, id: i64) -> String {
        let Some(g) = self.groups.iter().find(|g| g.id == id) else { return format!("#{id}") };
        match self.groups.iter().find(|p| p.id == g.parent_id && g.parent_id != 0) {
            Some(parent) => format!("{} · {}", parent.name, g.name),
            None => g.name.clone(),
        }
    }

    fn group_open(&self, id: i64) -> bool {
        let Some(g) = self.groups.iter().find(|g| g.id == id) else { return true };
        g.is_open() && self.groups.iter().find(|p| p.id == g.parent_id).is_none_or(PlanGroup::is_open)
    }

    pub fn sold<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Plan> + 'a {
        self.plans.iter().filter(move |p| p.type_slug == kind && p.is_sold() && self.group_open(p.group()))
    }

    pub fn groups_of(&self, kind: &str) -> Vec<i64> {
        let mut v = Vec::new();
        for p in self.sold(kind) {
            if !v.contains(&p.group()) {
                v.push(p.group());
            }
        }
        v
    }
}

#[derive(Debug, Clone, Default)]
pub struct OrderPrice {
    pub total: Option<f64>,
    pub total_with_backups: Option<f64>,
    pub renewal: Option<f64>,
    pub renewal_with_backups: Option<f64>,
    pub availability: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChangePrice {
    pub now: f64,
    pub then: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub key: String,
    pub base: i64,
    pub current: i64,
    pub max: i64,
    pub step: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ResourcesPrice {
    pub now: Option<f64>,
    pub increase: f64,
    pub total: f64,
    pub availability: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct IpPrice {
    pub buy: Option<f64>,
    pub renewal: Option<f64>,
    pub change: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PayMethod {
    #[serde(deserialize_with = "de::s")]
    pub slug: String,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::s")]
    pub group: String,
    #[serde(deserialize_with = "de::i")]
    pub min: i64,
    #[serde(deserialize_with = "de::oi")]
    pub max: Option<i64>,
    #[serde(deserialize_with = "de::of")]
    pub fee: Option<f64>,
    #[serde(deserialize_with = "de::i")]
    pub order: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Invoice {
    pub id: i64,
    pub status: String,
    pub link: Option<String>,
    pub address: Option<String>,
    pub send: Option<String>,
    pub qr: Option<String>,
    pub file: Option<String>,
}

fn web_url(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}

fn invoice(v: &Value) -> Invoice {
    let nested = ["/invoice", "/data/invoice", "/transaction/invoice", "/transactions/0/invoice", "/items/0", "/data"];
    let v = nested.iter().find_map(|p| v.pointer(p).filter(|x| x.is_object())).unwrap_or(v);
    let text = |p: &str| v.pointer(p).map(de::value_to_string).filter(|s| !s.is_empty());
    let send = text("/payload/amount")
        .map(|a| format!("{a} {}", text("/payload/currency").unwrap_or_default()).trim().to_string());
    Invoice {
        id: v.get("id").and_then(de::value_to_i64).unwrap_or(0),
        status: text("/status").unwrap_or_default(),
        link: text("/link").or_else(|| text("/payload/url")).filter(|s| web_url(s)),
        address: text("/payload/address"),
        send,
        qr: text("/payload/qr").filter(|s| !s.starts_with("data:") && !web_url(s)),
        file: text("/payload/fileUrl").filter(|s| web_url(s)),
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutopayConfig {
    #[serde(deserialize_with = "de::s")]
    pub payment_method_id: String,
    #[serde(deserialize_with = "de::money")]
    pub balance_amount_threshold: f64,
    #[serde(deserialize_with = "de::money")]
    pub payment_amount: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedMethod {
    #[serde(deserialize_with = "de::s")]
    pub id: String,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::s")]
    pub payment_method_slug: String,
    pub details: Value,
}

impl SavedMethod {
    pub fn title(&self) -> String {
        self.details.get("displayName").map(de::value_to_string).filter(|s| !s.is_empty()).unwrap_or_else(|| match self
            .payment_method_slug
            .as_str()
        {
            CARD => "Bank card".into(),
            SBP => "SBP".into(),
            other => other.into(),
        })
    }
}

pub const CARD: &str = "yookassa:bank_card";
pub const SBP: &str = "yookassa:sbp";
const RECURRENT: &str = "recurrent_payments";

#[derive(Debug, Clone, Default)]
pub struct Autopay {
    pub available: bool,
    pub config: Option<AutopayConfig>,
    pub methods: Vec<SavedMethod>,
    pub consent: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WithdrawMethod {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::s")]
    pub name: String,
    #[serde(deserialize_with = "de::i")]
    pub min: i64,
    #[serde(deserialize_with = "de::oi")]
    pub max: Option<i64>,
    #[serde(deserialize_with = "de::of")]
    pub fee: Option<f64>,
    #[serde(deserialize_with = "de::s")]
    pub fixed_fee: String,
    #[serde(deserialize_with = "de::s")]
    pub placeholder: String,
    pub payload: Value,
}

impl WithdrawMethod {
    pub fn needs_documents(&self) -> bool {
        self.payload.get("type").and_then(Value::as_str) == Some("legal")
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Withdrawal {
    #[serde(deserialize_with = "de::i")]
    pub id: i64,
    #[serde(deserialize_with = "de::money")]
    pub amount: f64,
    #[serde(deserialize_with = "de::s")]
    pub status: String,
    #[serde(deserialize_with = "de::s")]
    pub created_at: String,
    #[serde(deserialize_with = "de::s")]
    pub method: String,
    #[serde(deserialize_with = "de::s")]
    pub reason: String,
}

fn availability(v: &Value) -> String {
    v.pointer("/availability/status").map(de::value_to_string).unwrap_or_default()
}

const fn is_refused(e: &ApiError) -> bool {
    matches!(e, ApiError::Api { status: 400 | 403 | 404 | 422, .. })
}

fn document_url(url: &str) -> String {
    if web_url(url) { url.to_string() } else { format!("https://io.aeza.net/legal/{url}") }
}

impl Client {
    pub async fn catalog(&self) -> Result<Catalog> {
        let (plans, groups) = tokio::join!(self.items("/services/products"), self.items("/services/groups"));
        Ok(Catalog { plans: plans?, groups: groups? })
    }

    pub async fn order_price(&self, plan: i64, term: &str, count: i64) -> Result<OrderPrice> {
        let query =
            [("productId", plan.to_string()), ("paymentTerm", term.to_string()), ("termCount", count.to_string())];
        let v: Value = self.get("/services/orders/price", &query).await?;
        Ok(OrderPrice {
            total: major(v.get("totalPrice")),
            total_with_backups: major(v.get("totalPriceWithBackups")),
            renewal: major(v.get("prolongPrice")),
            renewal_with_backups: major(v.get("prolongPriceWithBackups")),
            availability: availability(&v),
        })
    }

    pub async fn order(&self, order: Value) -> Result<Option<String>> {
        self.buy("/services/orders", &json!({ "method": "balance", "orders": [order] })).await
    }

    pub async fn upgrades(&self, group: i64, current: i64, order: Option<i64>) -> Result<Vec<Plan>> {
        let plans: Vec<Plan> = self.items("/services/products").await?;
        let me = plans.iter().find(|p| p.id == current);
        let group = me.map_or(group, Plan::group);
        let Some(order) = me.map(|p| p.order).or(order) else { return Ok(Vec::new()) };
        let mut v: Vec<Plan> = plans.into_iter().filter(|p| p.group() == group && p.order > order).collect();
        v.sort_by_key(|p| p.order);
        Ok(v)
    }

    pub async fn change_plan_price(&self, id: i64, plan: i64) -> Result<ChangePrice> {
        let v: Value = self.get(&format!("/services/{id}/change-product"), &[("productId", plan.to_string())]).await?;
        match (major(v.get("price")), major(v.get("totalPriceAfterChange"))) {
            (Some(now), Some(then)) if now >= 0.0 && then >= 0.0 => Ok(ChangePrice { now, then }),
            _ => Err(ApiError::Decode("no price in the reply".into())),
        }
    }

    pub async fn change_plan(&self, id: i64, plan: i64) -> Result<Option<String>> {
        self.buy(&format!("/services/{id}/change-product"), &json!({ "method": "balance", "productId": plan })).await
    }

    pub async fn resources(&self, id: i64) -> Result<Vec<Resource>> {
        let v: Map<String, Value> = self.get(&format!("/services/{id}/resources"), &[]).await?;
        let mut out: Vec<Resource> = v
            .iter()
            .filter(|(_, r)| r.is_object())
            .map(|(key, r)| {
                let n = |k: &str| r.get(k).and_then(de::value_to_i64).unwrap_or(0);
                let (base, current, max, step) = (n("base"), n("current"), n("max"), n("step").max(1));
                Resource { key: key.clone(), base, current, max, step }
            })
            .collect();
        out.sort_by_key(|r| ["cpu", "ram", "rom"].iter().position(|k| *k == r.key).unwrap_or(9));
        Ok(out)
    }

    pub async fn resources_price(&self, id: i64, values: &Value) -> Result<ResourcesPrice> {
        let path = format!("/services/{id}/additional-resources/get-price");
        let body = json!({ "additionalResources": values });
        let v: Value = decode(&self.request(Method::POST, &path, &[], Some(&body)).await?)?;
        Ok(ResourcesPrice {
            now: major(v.get("oneTimePayment")),
            increase: major(v.get("priceIncrease")).unwrap_or(0.0),
            total: major(v.get("totalPrice")).unwrap_or(0.0),
            availability: availability(&v),
        })
    }

    pub async fn add_resources(&self, id: i64, values: &Value) -> Result<Option<String>> {
        let body = json!({ "method": "balance", "additionalResources": values });
        self.buy(&format!("/services/{id}/additional-resources"), &body).await
    }

    pub async fn ip_price(&self, id: i64) -> Result<IpPrice> {
        let v: Value = self.get(&format!("/services/{id}/networks/ipv4/price"), &[]).await?;
        Ok(IpPrice {
            buy: major(v.get("installPrice")).filter(|p| *p > 0.0),
            renewal: major(v.get("price")),
            change: major(v.get("changePrice")).filter(|p| *p > 0.0),
        })
    }

    pub async fn buy_ip(&self, id: i64, domain: &str) -> Result<Option<String>> {
        self.buy(&format!("/services/{id}/networks/ipv4"), &json!({ "method": "balance", "domain": domain })).await
    }

    pub async fn replace_ip(&self, id: i64, key: &str) -> Result<Option<String>> {
        self.buy(&format!("/services/{id}/networks/ipv4/{key}/change"), &json!({ "method": "balance" })).await
    }

    pub async fn pay_methods(&self) -> Result<Vec<PayMethod>> {
        let mut v: Vec<PayMethod> = self.items("/billing/payment-methods").await?;
        v.retain(|m| !m.slug.is_empty() && m.slug != "balance");
        v.sort_by_key(|m| m.order);
        Ok(v)
    }

    pub async fn create_invoice(&self, method: &str, amount: i64) -> Result<Invoice> {
        let body = json!({ "method": method, "amount": amount });
        let v: Value = decode(&self.request(Method::POST, "/billing/invoices", &[], Some(&body)).await?)?;
        Ok(invoice(&v))
    }

    pub async fn invoice(&self, id: i64) -> Result<Invoice> {
        self.get::<Value>(&format!("/billing/invoices/{id}"), &[]).await.map(|v| invoice(&v))
    }

    pub async fn autopay(&self) -> Result<Autopay> {
        let (config, methods, consents) = tokio::join!(
            self.get::<Option<AutopayConfig>>("/billing/recurrent-payments/config", &[]),
            self.items::<SavedMethod>("/account/payment-methods"),
            self.get::<Value>("/consent/me", &[]),
        );
        let methods = match methods {
            Ok(m) => m,
            Err(e) if is_refused(&e) => return Ok(Autopay::default()),
            Err(e) => return Err(e),
        };
        let config = match config {
            Ok(c) => c.filter(|c| !c.payment_method_id.is_empty()),
            Err(e) if is_refused(&e) => None,
            Err(e) => return Err(e),
        };
        let consents = consents.unwrap_or_default();
        let consent = consents.as_array().into_iter().flatten().find(|c| {
            c.get("type").and_then(Value::as_str) == Some(RECURRENT)
                && c.get("needsDecision").and_then(Value::as_bool) == Some(true)
        });
        Ok(Autopay {
            available: true,
            config,
            methods: methods.into_iter().filter(|m| m.status != "deleted").collect(),
            consent: consent
                .map(|c| c.pointer("/document/url").and_then(Value::as_str).map(document_url).unwrap_or_default()),
        })
    }

    pub async fn accept_recurrent_terms(&self) -> Result<()> {
        let body = json!({ "consents": [{ "consentType": RECURRENT, "agreed": true }], "source": "lk_modal" });
        self.post("/consent", body).await
    }

    pub async fn set_autopay(&self, exists: bool, method: &str, threshold: i64, amount: i64) -> Result<()> {
        let body = json!({ "paymentMethodId": method, "balanceAmountThreshold": threshold, "paymentAmount": amount });
        if exists {
            self.send(Method::PATCH, "/billing/recurrent-payments/config", Some(body)).await
        } else {
            self.post("/billing/recurrent-payments/configure", body).await
        }
    }

    pub async fn disable_autopay(&self) -> Result<()> {
        self.delete("/billing/recurrent-payments").await
    }

    pub async fn link_method(&self, slug: &str) -> Result<Option<String>> {
        let body = json!({ "paymentMethodSlug": slug });
        let v: Value = decode(&self.request(Method::POST, "/account/payment-methods", &[], Some(&body)).await?)?;
        Ok(v.get("confirmationUrl").and_then(Value::as_str).filter(|s| web_url(s)).map(str::to_string))
    }

    pub async fn unlink_method(&self, id: &str) -> Result<()> {
        self.delete(&format!("/account/payment-methods/{id}")).await
    }

    pub async fn withdraw_methods(&self) -> Result<Vec<WithdrawMethod>> {
        match self.get::<Value>("/withdraws/methods", &[]).await? {
            Value::Array(a) => Ok(a.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect()),
            v => serde_json::from_value(v.get("items").cloned().unwrap_or_else(|| json!([])))
                .map_err(|e| ApiError::Decode(e.to_string())),
        }
    }

    pub async fn withdrawals(&self) -> Result<Vec<Withdrawal>> {
        self.first_page("/withdraws").await
    }

    pub async fn withdraw(&self, method: Option<i64>, wallet: &str, amount: i64) -> Result<()> {
        let mut body = json!({ "amount": amount });
        if let Some(m) = method {
            body["methodId"] = json!(m);
            body["wallet"] = json!(wallet);
        }
        self.post("/withdraws", body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoice_shapes() {
        let i = invoice(&json!({"id": 5, "status": "created", "payload": {"url": "https://pay.invalid/5"}}));
        assert_eq!((i.id, i.link.as_deref()), (5, Some("https://pay.invalid/5")));
        let i = invoice(&json!({"invoice": {"id": 6, "status": "created", "payload": {
            "address": "TXabc", "amount": 10.5, "currency": "USDT", "qr": "data:image/png;base64,AA"}}}));
        assert_eq!((i.id, i.address.as_deref(), i.send.as_deref()), (6, Some("TXabc"), Some("10.5 USDT")));
        assert_eq!(i.qr, None);
        let i = invoice(&json!({"id": 7, "link": "javascript:alert(1)", "payload": {}}));
        assert_eq!(i.link, None);
    }

    #[test]
    fn catalog_hides_unsold() {
        let plan = |id: i64, extra: Value| {
            let mut v = json!({"id": id, "typeSlug": "vps", "groupId": 1, "prices": {"base": {"month": 100}}});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            serde_json::from_value::<Plan>(v).unwrap()
        };
        let c = Catalog {
            plans: vec![
                plan(1, json!({})),
                plan(2, json!({"isAvailable": false})),
                plan(3, json!({"tags": ["custom"]})),
                plan(4, json!({"groupId": 2})),
                plan(5, json!({"prices": {"base": {"month": 0}}})),
            ],
            groups: vec![
                serde_json::from_value(json!({"id": 1, "name": "AMD", "parentId": 9})).unwrap(),
                serde_json::from_value(json!({"id": 2, "name": "X", "isAvailable": false})).unwrap(),
                serde_json::from_value(json!({"id": 9, "name": "Vienna"})).unwrap(),
            ],
        };
        assert_eq!(c.sold("vps").map(|p| p.id).collect::<Vec<_>>(), [1]);
        assert_eq!(c.groups_of("vps"), [1]);
        assert_eq!(c.group_name(1), "Vienna · AMD");
        assert_eq!(to_minor(19.99), 1999);
    }
}
