use std::time::Duration;

use serde_json::json;

use super::*;
use crate::testutil::{Mock, ok};

fn client(m: &Mock) -> Client {
    Client::new(&format!("{}/", m.url), " key-1 ").unwrap().with_retry_delays(vec![Duration::ZERO, Duration::ZERO])
}

#[tokio::test]
async fn sends_key_and_language() {
    let m = Mock::start(|_, _| ok(&json!({"email": "a@b.c", "balance": 100}))).await;
    let a = client(&m).account().await.unwrap();
    assert_eq!(a.email, "a@b.c");
    assert!((a.balance - 1.0).abs() < 1e-9);
    let r = m.last("GET", "/accounts/me").unwrap();
    assert_eq!(r.header("x-api-key"), Some("key-1"));
    assert!(r.header("accept-language").is_some());
    assert!(r.header("user-agent").unwrap().starts_with("azc-rs/"));
}

#[tokio::test]
async fn paginates_until_total() {
    let m = Mock::start(|r, _| {
        let offset: usize = r.query.split('&').find_map(|p| p.strip_prefix("offset=")).unwrap().parse().unwrap();
        let items: Vec<_> = (offset..(offset + 100).min(250)).map(|i| json!({"id": i})).collect();
        ok(&json!({"items": items, "total": 250}))
    })
    .await;
    let list = client(&m).services().await.unwrap();
    assert_eq!(list.len(), 250);
    assert_eq!(list[249].id, 249);
    assert_eq!(m.count("GET", "/services"), 3);
}

#[tokio::test]
async fn stops_on_empty_page() {
    let m = Mock::start(|_, hit| {
        ok(&json!({"items": if hit == 0 { vec![json!({"id": 1})] } else { vec![] }, "total": 10}))
    })
    .await;
    assert_eq!(client(&m).ssh_keys().await.unwrap().len(), 1);
    assert_eq!(m.count("GET", "/services/ssh-keys"), 2);
}

#[tokio::test]
async fn falls_back_without_pagination_on_400() {
    let m = Mock::start(|r, _| {
        if r.query.is_empty() {
            ok(&json!({"items": [{"id": 1}, {"id": 2}]}))
        } else {
            (400, r#"{"error":"bad"}"#.into())
        }
    })
    .await;
    let c = client(&m);
    assert_eq!(c.domains().await.unwrap().len(), 2);
    assert_eq!(c.notifications().await.unwrap().len(), 2);
    let os = c.operating_systems().await.unwrap();
    assert_eq!(os.len(), 2);
}

#[tokio::test]
async fn retries_transient_get() {
    let m = Mock::start(|_, hit| {
        if hit < 2 { (504, "<title>504 Gateway Time-out</title>".into()) } else { ok(&json!({"open": []})) }
    })
    .await;
    let t = client(&m).tickets().await.unwrap();
    assert!(t.open.is_empty());
    assert_eq!(m.count("GET", "/support/tickets"), 3);
}

#[tokio::test]
async fn gives_up_after_retries() {
    let m = Mock::start(|_, _| (503, String::new())).await;
    let e = client(&m).tickets().await.unwrap_err();
    assert_eq!(e, ApiError::Api { status: 503, code: String::new(), message: String::new() });
    assert_eq!(m.count("GET", "/support/tickets"), 3);
}

#[tokio::test]
async fn key_does_not_follow_redirects() {
    let other = Mock::start(|_, _| ok(&json!({}))).await;
    let target = format!("{}/accounts/me", other.url);
    let m = Mock::start(move |_, _| (302, target.clone())).await;
    assert!(matches!(client(&m).account().await, Err(ApiError::Api { status: 302, .. })));
    assert!(other.requests().is_empty());
}

#[tokio::test]
async fn never_retries_mutations() {
    let m = Mock::start(|_, _| (504, String::new())).await;
    assert!(client(&m).ctl(5, "restart", false).await.is_err());
    assert_eq!(m.count("POST", "/services/5/ctl/restart"), 1);
}

#[tokio::test]
async fn does_not_retry_client_errors() {
    let m = Mock::start(|_, _| (401, r#"{"error":"not_auth"}"#.into())).await;
    assert!(matches!(client(&m).account().await, Err(ApiError::Api { status: 401, .. })));
    assert_eq!(m.count("GET", "/accounts/me"), 1);
}

#[tokio::test]
async fn network_error() {
    crate::testutil::install_crypto();
    let c = Client::new("http://127.0.0.1:9", "k").unwrap().with_retry_delays(vec![]);
    assert!(matches!(c.account().await, Err(ApiError::Network(_))));
}

#[tokio::test]
async fn decode_errors_and_data_envelope() {
    let m = Mock::start(|r, _| match r.path.as_str() {
        "/accounts/me" => ok(&json!({"data": {"email": "x@y.z"}})),
        "/support/tickets" => (200, "not json".into()),
        _ => (200, String::new()),
    })
    .await;
    let c = client(&m);
    assert_eq!(c.account().await.unwrap().email, "x@y.z");
    assert!(matches!(c.tickets().await, Err(ApiError::Decode(_))));
    assert!(c.api_keys().await.is_err());
}

#[tokio::test]
async fn service_actions_send_expected_bodies() {
    let m = Mock::start(|r, _| match r.path.as_str() {
        "/services/1/remote/vnc" => ok(&json!({"address": "vnc://h:5900", "password": "p"})),
        "/services/1/prices" => ok(&json!({"prices": {"month": 45000, "year": 475200}})),
        "/services/1/stats/cpu_usage" => ok(&json!({"data": ["1", "2", "3"]})),
        _ => (204, String::new()),
    })
    .await;
    let c = client(&m);
    c.ctl(1, "restart", true).await.unwrap();
    assert_eq!(m.last("POST", "/services/1/ctl/restart").unwrap().json(), json!({"force": true}));
    c.ctl(1, "resume", true).await.unwrap();
    assert_eq!(m.last("POST", "/services/1/ctl/resume").unwrap().json(), json!({}));
    c.reinstall(1, "ubuntu", "", "pw", &[3, 4]).await.unwrap();
    assert_eq!(
        m.last("POST", "/services/1/reinstall").unwrap().json(),
        json!({"os": "ubuntu", "recipe": "", "password": "pw", "sshKeyIds": [3, 4]})
    );
    c.reinstall(1, "debian", "r", "pw", &[]).await.unwrap();
    assert!(m.last("POST", "/services/1/reinstall").unwrap().json().get("sshKeyIds").is_none());
    c.change_password(1, "new").await.unwrap();
    assert_eq!(m.last("POST", "/services/1/change-password").unwrap().json(), json!({"password": "new"}));
    c.rescue(1, true).await.unwrap();
    c.rescue(1, false).await.unwrap();
    assert_eq!(m.count("POST", "/services/1/rescue"), 1);
    assert_eq!(m.count("POST", "/services/1/rescue/leave"), 1);
    let v = c.vnc(1).await.unwrap();
    assert_eq!((v.address.as_str(), v.password.as_str()), ("vnc://h:5900", "p"));
    c.edit_service(1, Some("web"), None).await.unwrap();
    assert_eq!(m.last("PATCH", "/services/1").unwrap().json(), json!({"name": "web"}));
    c.edit_service(1, None, Some(false)).await.unwrap();
    assert_eq!(m.last("PATCH", "/services/1").unwrap().json(), json!({"autoProlong": false}));
    c.prolong(1, "month", 3).await.unwrap();
    assert_eq!(
        m.last("POST", "/services/1/prolong").unwrap().json(),
        json!({"method": "balance", "paymentTerm": "month", "count": 3})
    );
    assert_eq!(c.service_prices(1).await.unwrap(), vec![("month".into(), 450.0), ("year".into(), 4752.0)]);
    assert_eq!(c.stats(1, "cpu_usage").await.unwrap(), vec![1.0, 2.0, 3.0]);
    assert!(m.last("GET", "/services/1/stats/cpu_usage").unwrap().query.contains("resolution=60"));
    c.create_backup(1, "b").await.unwrap();
    c.restore_backup(1, 9).await.unwrap();
    c.delete_backup(1, 9).await.unwrap();
    assert_eq!(m.count("POST", "/services/1/backups/9/restore"), 1);
    assert_eq!(m.count("DELETE", "/services/1/backups/9"), 1);
    c.delete_service(1).await.unwrap();
    assert_eq!(m.count("DELETE", "/services/1"), 1);
}

#[tokio::test]
async fn other_endpoints() {
    let m = Mock::start(|r, _| match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/errors") => ok(&json!({"zz_mock": {"en": "Mock error"}})),
        ("GET", "/services/2") => ok(&json!({"id": 2, "name": "db"})),
        ("GET", "/services/operating-systems/recipes") => ok(&json!([{"slug": "docker", "name": "Docker"}])),
        ("GET", _) => ok(&json!({"items": [{"id": 1}], "total": 1})),
        _ => (201, "{}".into()),
    })
    .await;
    let c = client(&m);
    c.load_error_texts().await;
    assert_eq!(c.service(2).await.unwrap().name, "db");
    assert_eq!(c.expiring().await.unwrap().len(), 1);
    assert_eq!(c.transactions().await.unwrap().len(), 1);
    assert_eq!(c.sessions().await.unwrap().len(), 1);
    assert_eq!(c.ipv4(2).await.unwrap().len(), 1);
    assert_eq!(c.backups(2).await.unwrap().len(), 1);
    assert_eq!(c.records(3).await.unwrap().len(), 1);
    assert_eq!(c.ticket_messages(4).await.unwrap().len(), 1);
    assert_eq!(c.os_recipes().await.unwrap(), vec![Choice::new("docker", "Docker")]);
    c.create_ssh_key("k", "ssh-ed25519 AAA", true).await.unwrap();
    assert_eq!(
        m.last("POST", "/services/ssh-keys").unwrap().json(),
        json!({"name": "k", "publicKey": "ssh-ed25519 AAA", "autoAssign": true})
    );
    c.delete_ssh_key(7).await.unwrap();
    c.create_record(3, json!({"type": "A"})).await.unwrap();
    c.update_record(3, 8, json!({"isEnabled": false})).await.unwrap();
    assert_eq!(m.last("PATCH", "/domains/3/records/8").unwrap().json(), json!({"isEnabled": false}));
    c.delete_record(3, 8).await.unwrap();
    c.ticket_reply(4, "hi", &[]).await.unwrap();
    c.ticket_read(4).await.unwrap();
    c.ticket_solve(4).await.unwrap();
    c.create_ticket("t", "b", Some(2), Some(7), &[9]).await.unwrap();
    assert_eq!(
        m.last("POST", "/support/tickets").unwrap().json(),
        json!({"name": "t", "body": "b", "serviceId": 2, "categoryId": 7, "fileIds": [9]})
    );
    c.create_ticket("t", "b", None, None, &[]).await.unwrap();
    assert!(m.last("POST", "/support/tickets").unwrap().json().get("serviceId").is_none());
    c.notifications_read_all().await.unwrap();
    c.notification_read(5).await.unwrap();
    assert_eq!(m.count("POST", "/notifications/5/read"), 1);
    assert_eq!(m.count("POST", "/support/tickets/4/archive"), 1);
}
