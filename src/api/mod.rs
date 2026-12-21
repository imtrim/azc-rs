pub mod billing;
pub mod de;
mod error;
pub mod models;
pub mod parse;
#[cfg(test)]
mod tests;

use std::time::Duration;

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub use error::{ApiError, Result};
use models::{
    Account, ApiKey, ApiKeyCreated, Backup, Bonus, Choice, DnsRecord, Domain, Expiring, Ipv4, Ipv6, ListResp,
    Notification, PriceBreakdown, RecordType, Referral, ReferralOp, ReferralProgram, Service, ServiceLimit,
    ServiceType, Session, SshKey, SystemAlert, TicketMessage, Tickets, Transaction, Vnc,
};

pub const DEFAULT_BASE_URL: &str = "https://my.aeza.net/api/v2";
const PAGE: usize = 100;
const MAX_PAGES: usize = 50;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

fn decode<T: DeserializeOwned>(text: &str) -> Result<T> {
    let v: Value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))?
    };
    let v = match v {
        Value::Object(mut o) if o.len() == 1 && o.get("data").is_some_and(Value::is_object) => {
            o.remove("data").unwrap_or(Value::Null)
        }
        other => other,
    };
    serde_json::from_value(v).map_err(|e| ApiError::Decode(e.to_string()))
}

const fn is_bad_request(e: &ApiError) -> bool {
    matches!(e, ApiError::Api { status: 400, .. })
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    key: String,
    retry_delays: Vec<Duration>,
    #[cfg(feature = "demo")]
    demo: Option<std::sync::Arc<std::sync::Mutex<crate::demo::Demo>>>,
}

impl Client {
    pub fn new(base: &str, key: &str) -> Result<Self> {
        if reqwest::header::HeaderValue::from_str(key.trim()).is_err() {
            return Err(ApiError::InvalidKey);
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("azc-rs/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|e| ApiError::from_reqwest(&e))?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            key: key.trim().to_string(),
            retry_delays: RETRY_DELAYS.to_vec(),
            #[cfg(feature = "demo")]
            demo: (base == crate::demo::BASE_URL).then(|| std::sync::Arc::new(crate::demo::Demo::new().into())),
        })
    }

    #[cfg(test)]
    pub fn with_retry_delays(mut self, delays: Vec<Duration>) -> Self {
        self.retry_delays = delays;
        self
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<String> {
        let mut attempt = 0;
        loop {
            match self.request_once(method.clone(), path, query, body).await {
                Err(e) if method == Method::GET && e.is_transient() && attempt < self.retry_delays.len() => {
                    tokio::time::sleep(self.retry_delays[attempt]).await;
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    async fn request_once(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<String> {
        #[cfg(feature = "demo")]
        if let Some(demo) = &self.demo {
            tokio::time::sleep(crate::demo::delay(method.as_str(), path)).await;
            let mut demo = demo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (status, text) = demo.handle(method.as_str(), path, query, body);
            return if status == 200 { Ok(text) } else { Err(ApiError::from_body(status, &text)) };
        }
        let mut rb = self
            .http
            .request(method, format!("{}{path}", self.base))
            .header("x-api-key", &self.key)
            .header("accept", "application/json")
            .header("accept-language", "en");
        if !query.is_empty() {
            rb = rb.query(query);
        }
        if let Some(b) = body {
            rb = rb.json(b);
        }
        let resp = rb.send().await.map_err(|e| ApiError::from_reqwest(&e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| ApiError::from_reqwest(&e))?;
        if status.is_success() { Ok(text) } else { Err(ApiError::from_body(status.as_u16(), &text)) }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        decode(&self.request(Method::GET, path, query, None).await?)
    }

    async fn get_with_fallback<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        match self.get(path, query).await {
            Err(e) if is_bad_request(&e) => self.get(path, &[]).await,
            other => other,
        }
    }

    async fn send(&self, method: Method, path: &str, body: Option<Value>) -> Result<()> {
        self.request(method, path, &[], body.as_ref()).await.map(drop)
    }

    async fn post(&self, path: &str, body: Value) -> Result<()> {
        self.send(Method::POST, path, Some(body)).await
    }

    async fn post_empty(&self, path: &str) -> Result<()> {
        self.send(Method::POST, path, None).await
    }

    async fn delete(&self, path: &str) -> Result<()> {
        self.send(Method::DELETE, path, None).await
    }

    async fn items<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>> {
        self.get::<ListResp<T>>(path, &[]).await.map(|l| l.items)
    }

    async fn list_all<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>> {
        let mut out = Vec::new();
        for _ in 0..MAX_PAGES {
            let query = [("offset", out.len().to_string()), ("limit", PAGE.to_string())];
            let page: ListResp<T> = match self.get(path, &query).await {
                Ok(p) => p,
                Err(e) if is_bad_request(&e) && out.is_empty() => return self.items(path).await,
                Err(e) => return Err(e),
            };
            let got = page.items.len();
            out.extend(page.items);
            if got == 0 || out.len() as i64 >= page.total {
                break;
            }
        }
        Ok(out)
    }

    async fn first_page<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>> {
        let query = [("offset", "0".to_string()), ("limit", PAGE.to_string())];
        self.get_with_fallback::<ListResp<T>>(path, &query).await.map(|l| l.items)
    }

    pub async fn load_error_texts(&self) {
        if let Ok(v) = self.get::<Value>("/errors", &[]).await {
            error::set_error_texts(&v);
        }
    }

    pub async fn account(&self) -> Result<Account> {
        self.get("/accounts/me", &[]).await
    }

    pub async fn set_profile_name(&self, name: &str) -> Result<()> {
        self.send(Method::PATCH, "/accounts/me", Some(json!({ "profile": { "name": name } }))).await
    }

    pub async fn change_account_password(&self, current: &str, new: &str) -> Result<()> {
        self.send(Method::PUT, "/accounts/me/password", Some(json!({ "password": current, "newPassword": new }))).await
    }

    pub async fn transactions(&self) -> Result<Vec<Transaction>> {
        self.first_page("/billing/transactions").await
    }

    pub async fn api_keys(&self) -> Result<Vec<ApiKey>> {
        self.items("/api-keys").await
    }

    pub async fn service_types(&self) -> Result<Vec<ServiceType>> {
        self.list_all("/services/types").await
    }

    pub async fn sessions(&self) -> Result<Vec<Session>> {
        self.items("/sessions").await
    }

    pub async fn close_session(&self, id: i64) -> Result<()> {
        self.delete(&format!("/sessions/{id}")).await
    }

    pub async fn close_other_sessions(&self) -> Result<()> {
        self.delete("/sessions/other").await
    }

    pub async fn create_api_key(&self, name: &str, ips: &[String]) -> Result<ApiKeyCreated> {
        let body = json!({ "name": name, "ips": ips, "isActive": true });
        decode(&self.request(Method::POST, "/api-keys", &[], Some(&body)).await?)
    }

    pub async fn edit_api_key(&self, id: i64, body: Value) -> Result<()> {
        self.send(Method::PATCH, &format!("/api-keys/{id}"), Some(body)).await
    }

    pub async fn delete_api_key(&self, id: i64) -> Result<()> {
        self.delete(&format!("/api-keys/{id}")).await
    }

    pub async fn notifications(&self) -> Result<Vec<Notification>> {
        self.list_all("/notifications").await
    }

    pub async fn notifications_read_all(&self) -> Result<()> {
        self.post_empty("/notifications/read").await
    }

    pub async fn notification_read(&self, id: i64) -> Result<()> {
        self.post_empty(&format!("/notifications/{id}/read")).await
    }

    pub async fn services(&self) -> Result<Vec<Service>> {
        self.list_all("/services").await
    }

    pub async fn service(&self, id: i64) -> Result<Service> {
        self.get(&format!("/services/{id}"), &[]).await
    }

    pub async fn expiring(&self) -> Result<Vec<Expiring>> {
        self.items("/services/expiring").await
    }

    pub async fn ctl(&self, id: i64, action: &str, force: bool) -> Result<()> {
        let body = if action == "resume" { json!({}) } else { json!({ "force": force }) };
        self.post(&format!("/services/{id}/ctl/{action}"), body).await
    }

    pub async fn reinstall(&self, id: i64, os: &str, recipe: &str, password: &str, ssh_keys: &[i64]) -> Result<()> {
        let mut body = json!({ "os": os, "recipe": recipe, "password": password });
        if !ssh_keys.is_empty() {
            body["sshKeyIds"] = json!(ssh_keys);
        }
        self.post(&format!("/services/{id}/reinstall"), body).await
    }

    pub async fn change_password(&self, id: i64, password: &str) -> Result<()> {
        self.post(&format!("/services/{id}/change-password"), json!({ "password": password })).await
    }

    pub async fn rescue(&self, id: i64, enter: bool) -> Result<()> {
        let suffix = if enter { "" } else { "/leave" };
        self.post_empty(&format!("/services/{id}/rescue{suffix}")).await
    }

    pub async fn vnc(&self, id: i64) -> Result<Vnc> {
        decode(&self.request(Method::POST, &format!("/services/{id}/remote/vnc"), &[], None).await?)
    }

    pub async fn edit_service(&self, id: i64, name: Option<&str>, auto_prolong: Option<bool>) -> Result<()> {
        let mut body = json!({});
        if let Some(n) = name {
            body["name"] = json!(n);
        }
        if let Some(a) = auto_prolong {
            body["autoProlong"] = json!(a);
        }
        self.send(Method::PATCH, &format!("/services/{id}"), Some(body)).await
    }

    pub async fn delete_service(&self, id: i64) -> Result<()> {
        self.delete(&format!("/services/{id}")).await
    }

    pub async fn service_prices(&self, id: i64) -> Result<Vec<(String, f64)>> {
        let v: Value = self.get(&format!("/services/{id}/prices"), &[]).await?;
        Ok(parse::prices(&v))
    }

    pub async fn prolong(&self, id: i64, term: &str, count: u32) -> Result<Option<String>> {
        let body = json!({ "method": "balance", "paymentTerm": term, "count": count });
        self.buy(&format!("/services/{id}/prolong"), &body).await
    }

    pub async fn prolong_bulk(&self, items: &[(i64, String)]) -> Result<Option<String>> {
        let items: Vec<Value> =
            items.iter().map(|(id, term)| json!({ "serviceId": id, "paymentTerm": term, "count": 1 })).collect();
        self.buy("/services/prolong/bulk", &json!({ "method": "balance", "items": items })).await
    }

    async fn buy(&self, path: &str, body: &Value) -> Result<Option<String>> {
        let v: Value = decode(&self.request(Method::POST, path, &[], Some(body)).await?)?;
        Ok(v.pointer("/invoice/status").and_then(Value::as_str).map(str::to_string))
    }

    pub async fn service_command(&self, id: i64, command: &str, body: Value) -> Result<()> {
        self.post(&format!("/services/{id}/command/{command}"), body).await
    }

    pub async fn panel_link(&self, id: i64) -> Result<String> {
        let v: Value = decode(&self.request(Method::POST, &format!("/services/{id}/goto"), &[], None).await?)?;
        Ok(v.get("link").map(de::value_to_string).unwrap_or_default())
    }

    pub async fn stats(&self, id: i64, stat: &str) -> Result<Vec<f64>> {
        let to = chrono::Utc::now();
        let from = to - chrono::TimeDelta::hours(1);
        let query = [("resolution", "60".to_string()), ("fromDate", from.to_rfc3339()), ("toDate", to.to_rfc3339())];
        let v: Value = self.get(&format!("/services/{id}/stats/{stat}"), &query).await?;
        Ok(parse::series(v.get("data").unwrap_or(&v)))
    }

    pub async fn ipv4(&self, id: i64) -> Result<Vec<Ipv4>> {
        self.items(&format!("/services/{id}/networks/ipv4")).await
    }

    pub async fn ipv6(&self, id: i64) -> Result<Vec<Ipv6>> {
        self.items(&format!("/services/{id}/networks/ipv6")).await
    }

    pub async fn edit_ptr(&self, id: i64, key: &str, domain: &str) -> Result<()> {
        self.post(&format!("/services/{id}/networks/ipv4/{key}/edit-ptr"), json!({ "domain": domain })).await
    }

    pub async fn make_main_ip(&self, id: i64, key: &str) -> Result<()> {
        self.post_empty(&format!("/services/{id}/networks/ipv4/{key}/make-main")).await
    }

    pub async fn operating_systems(&self) -> Result<Vec<Choice>> {
        let v: Value = self.get_with_fallback("/services/operating-systems", &[("limit", "500".into())]).await?;
        Ok(parse::choices(&v))
    }

    pub async fn os_recipes(&self) -> Result<Vec<Choice>> {
        let v: Value = self.get("/services/operating-systems/recipes", &[]).await?;
        Ok(parse::choices(&v))
    }

    pub async fn backups(&self, id: i64) -> Result<Vec<Backup>> {
        self.list_all(&format!("/services/{id}/backups")).await
    }

    pub async fn create_backup(&self, id: i64, name: &str) -> Result<()> {
        self.post(&format!("/services/{id}/backups"), json!({ "name": name })).await
    }

    pub async fn backups_price(&self, id: i64) -> Result<Option<f64>> {
        let v: Value = self.get(&format!("/services/{id}/backups/price"), &[]).await?;
        Ok(parse::price(&v))
    }

    pub async fn set_backups(&self, id: i64, on: bool) -> Result<()> {
        if on {
            self.post(&format!("/services/{id}/backups/enable"), json!({ "method": "balance" })).await
        } else {
            self.post_empty(&format!("/services/{id}/backups/disable")).await
        }
    }

    pub async fn set_backup_schedule(&self, id: i64, body: Value) -> Result<()> {
        self.post(&format!("/services/{id}/backups/schedule"), body).await
    }

    pub async fn delete_backup_schedule(&self, id: i64) -> Result<()> {
        self.delete(&format!("/services/{id}/backups/schedule")).await
    }

    pub async fn restore_backup(&self, id: i64, backup: i64) -> Result<()> {
        self.post_empty(&format!("/services/{id}/backups/{backup}/restore")).await
    }

    pub async fn delete_backup(&self, id: i64, backup: i64) -> Result<()> {
        self.delete(&format!("/services/{id}/backups/{backup}")).await
    }

    pub async fn ssh_keys(&self) -> Result<Vec<SshKey>> {
        self.list_all("/services/ssh-keys").await
    }

    pub async fn create_ssh_key(&self, name: &str, public_key: &str, auto_assign: bool) -> Result<()> {
        self.post("/services/ssh-keys", json!({ "name": name, "publicKey": public_key, "autoAssign": auto_assign }))
            .await
    }

    pub async fn edit_ssh_key(&self, id: i64, name: &str, public_key: &str, auto_assign: bool) -> Result<()> {
        let body = json!({ "name": name, "publicKey": public_key, "autoAssign": auto_assign });
        self.send(Method::PATCH, &format!("/services/ssh-keys/{id}"), Some(body)).await
    }

    pub async fn delete_ssh_key(&self, id: i64) -> Result<()> {
        self.delete(&format!("/services/ssh-keys/{id}")).await
    }

    pub async fn domains(&self) -> Result<Vec<Domain>> {
        self.list_all("/domains").await
    }

    pub async fn price_breakdown(&self, id: i64) -> Result<PriceBreakdown> {
        self.get(&format!("/services/{id}/price"), &[]).await
    }

    pub async fn limits(&self) -> Result<Vec<ServiceLimit>> {
        self.items("/services/limits").await
    }

    pub async fn bonuses(&self) -> Result<Vec<Bonus>> {
        self.items("/bonuses").await
    }

    pub async fn activate_bonus(&self, id: i64) -> Result<()> {
        self.post_empty(&format!("/bonuses/{id}/activate")).await
    }

    pub async fn use_promo(&self, code: &str) -> Result<Option<Bonus>> {
        let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        let v: Value = decode(&self.request(Method::POST, &format!("/promo/giftcodes/{code}/use"), &[], None).await?)?;
        Ok(v.get("grantedBonus").and_then(|b| serde_json::from_value(b.clone()).ok()))
    }

    pub async fn alerts(&self, slots: &[&str]) -> Result<Vec<SystemAlert>> {
        let v: Value = self.get("/system/alerts", &[("slots", slots.join(","))]).await?;
        let items = match v {
            Value::Array(a) => a,
            Value::Object(mut o) => match o.remove("items") {
                Some(Value::Array(a)) => a,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let mut out: Vec<SystemAlert> =
            items.into_iter().filter_map(|x| serde_json::from_value::<SystemAlert>(x).ok()).collect();
        out.retain(SystemAlert::is_notice);
        out.dedup_by_key(|a| a.id);
        Ok(out)
    }

    pub async fn referral(&self) -> Result<Referral> {
        let (program, tiers, daily, history) = tokio::join!(
            self.get::<ReferralProgram>("/referral-programs", &[]),
            self.get::<Value>("/referral-programs/tiers", &[]),
            self.get::<Value>("/referral-programs/daily-stats", &[]),
            self.first_page::<ReferralOp>("/referral-programs/history"),
        );
        let withdrawals = self.withdrawals().await.unwrap_or_default();
        let num = |v: &Value, k: &str| v.get(k).and_then(de::value_to_f64).unwrap_or(0.0);
        let tiers =
            tiers.ok().and_then(|v| v.get("tiers").cloned()).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let daily =
            daily.ok().and_then(|v| v.get("items").cloned()).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        Ok(Referral {
            program: program?,
            tiers: tiers.iter().map(|t| (de::minor_to_major(num(t, "volume")), num(t, "percent"))).collect(),
            daily: daily.iter().map(|d| de::minor_to_major(num(d, "earned"))).collect(),
            history: history.unwrap_or_default(),
            withdrawals,
        })
    }

    pub async fn record_types(&self) -> Result<Vec<RecordType>> {
        self.items("/domains/record-types").await
    }

    pub async fn nameservers(&self) -> Result<Vec<String>> {
        self.items("/domains/nameservers").await
    }

    pub async fn add_domain(&self, name: &str) -> Result<Domain> {
        let body = json!({ "name": name });
        decode(&self.request(Method::POST, "/domains", &[], Some(&body)).await?)
    }

    pub async fn delete_domain(&self, id: i64) -> Result<()> {
        self.delete(&format!("/domains/{id}")).await
    }

    pub async fn verify_domain(&self, id: i64) -> Result<Domain> {
        decode(&self.request(Method::POST, &format!("/domains/{id}/verify"), &[], None).await?)
    }

    pub async fn check_delegation(&self, name: &str) -> Result<bool> {
        let body = json!({ "name": name });
        let v: Value = decode(&self.request(Method::POST, "/domains/check-delegation", &[], Some(&body)).await?)?;
        Ok(v.get("delegated").and_then(Value::as_bool).unwrap_or(false))
    }

    pub async fn schedule_ns_check(&self, id: i64) -> Result<()> {
        self.post_empty(&format!("/domains/{id}/schedule-ns-check")).await
    }

    pub async fn records(&self, domain: i64) -> Result<Vec<DnsRecord>> {
        self.list_all(&format!("/domains/{domain}/records")).await
    }

    pub async fn create_record(&self, domain: i64, body: Value) -> Result<()> {
        self.post(&format!("/domains/{domain}/records"), body).await
    }

    pub async fn update_record(&self, domain: i64, record: i64, body: Value) -> Result<()> {
        self.send(Method::PATCH, &format!("/domains/{domain}/records/{record}"), Some(body)).await
    }

    pub async fn delete_record(&self, domain: i64, record: i64) -> Result<()> {
        self.delete(&format!("/domains/{domain}/records/{record}")).await
    }

    pub async fn tickets(&self) -> Result<Tickets> {
        self.get("/support/tickets", &[]).await
    }

    pub async fn ticket_messages(&self, id: i64) -> Result<Vec<TicketMessage>> {
        self.items(&format!("/support/tickets/{id}/messages")).await
    }

    pub async fn ticket_reply(&self, id: i64, body: &str, files: &[i64]) -> Result<()> {
        let mut b = json!({ "body": body });
        if !files.is_empty() {
            b["fileIds"] = json!(files);
        }
        self.post(&format!("/support/tickets/{id}/messages"), b).await
    }

    pub async fn react(&self, ticket: i64, message: i64, reaction: &str) -> Result<()> {
        let path = format!("/support/tickets/{ticket}/messages/{message}/reaction");
        self.send(Method::PATCH, &path, Some(json!({ "reaction": reaction }))).await
    }

    pub async fn support_response_time(&self) -> Result<Option<f64>> {
        let v: Value = self.get("/support/average-response-time", &[]).await?;
        Ok(de::value_to_f64(&v)
            .or_else(|| ["data", "value", "seconds"].iter().find_map(|k| v.get(*k).and_then(de::value_to_f64))))
    }

    pub async fn upload_file(&self, path: &std::path::Path) -> Result<i64> {
        let name = path.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let owned = path.to_path_buf();
        let bytes = tokio::task::spawn_blocking(move || std::fs::read(owned))
            .await
            .map_err(|e| ApiError::Local(e.to_string()))?
            .map_err(|e| ApiError::Local(format!("{}: {e}", path.display())))?;
        let v: Value = decode(&self.request(Method::POST, "/files", &[], Some(&json!({ "name": name }))).await?)?;
        let field = |k: &str| v.get(k).map(de::value_to_string).unwrap_or_default();
        let (url, key) = (field("url"), field("key"));
        if url.is_empty() || key.is_empty() {
            return Err(ApiError::Decode("no upload URL for the file".into()));
        }
        let disposition =
            Some(field("contentDisposition")).filter(|d| !d.is_empty()).unwrap_or_else(|| "inline".into());
        let resp = self
            .http
            .put(&url)
            .header(reqwest::header::CONTENT_TYPE, crate::util::mime(&name))
            .header(reqwest::header::CONTENT_DISPOSITION, disposition)
            .body(bytes)
            .send()
            .await
            .map_err(|e| ApiError::from_reqwest(&e))?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            return Err(ApiError::Api {
                status,
                code: String::new(),
                message: "file storage rejected the upload".into(),
            });
        }
        let body = json!({ "key": key, "name": name });
        let saved: Value = decode(&self.request(Method::POST, "/files/save", &[], Some(&body)).await?)?;
        saved
            .get("id")
            .and_then(de::value_to_f64)
            .map(|id| id as i64)
            .ok_or_else(|| ApiError::Decode("file was not saved".into()))
    }

    pub async fn ticket_read(&self, id: i64) -> Result<()> {
        self.post_empty(&format!("/support/tickets/{id}/read")).await
    }

    pub async fn ticket_solve(&self, id: i64) -> Result<()> {
        self.post_empty(&format!("/support/tickets/{id}/archive")).await
    }

    pub async fn create_ticket(
        &self,
        name: &str,
        body: &str,
        service: Option<i64>,
        category: Option<i64>,
        files: &[i64],
    ) -> Result<()> {
        let mut b = json!({ "name": name, "body": body });
        if !files.is_empty() {
            b["fileIds"] = json!(files);
        }
        if let Some(s) = service {
            b["serviceId"] = json!(s);
        }
        if let Some(c) = category {
            b["categoryId"] = json!(c);
        }
        self.post("/support/tickets", b).await
    }

    pub async fn ticket_categories(&self) -> Result<Vec<Choice>> {
        let v: Value = self.get("/support/categories", &[]).await?;
        Ok(parse::categories(&v))
    }

    pub async fn rate_ticket(&self, id: i64, value: i64, comment: &str) -> Result<()> {
        let mut b = json!({ "value": value });
        if !comment.is_empty() {
            b["comment"] = json!(comment);
        }
        self.post(&format!("/support/tickets/{id}/rate"), b).await
    }
}
