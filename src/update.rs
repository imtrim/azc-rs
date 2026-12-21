use std::time::Duration;

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::version::{self, SemVer};

pub const REPO: &str = "imtrim/azc-rs";
const API: &str = "https://api.github.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag_name: String,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
}

impl Release {
    pub fn is_newer_than(&self, v: SemVer) -> bool {
        version::is_newer(&self.tag_name, v)
    }

    pub fn build_command(&self) -> String {
        format!("cargo install --locked --git https://github.com/{REPO} --tag {}", self.tag_name)
    }
}

#[derive(Clone)]
pub struct Updater {
    http: reqwest::Client,
    api: String,
    repo: String,
    token: Option<String>,
}

fn token_from_env() -> Option<String> {
    ["GH_TOKEN", "GITHUB_TOKEN"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .or_else(|| {
            let out = std::process::Command::new("gh").args(["auth", "token"]).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
        })
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

impl Updater {
    pub fn new(api: &str, repo: &str, token: Option<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("azc-rs/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { http, api: api.trim_end_matches('/').to_string(), repo: repo.to_string(), token })
    }

    pub fn from_env() -> Result<Self> {
        Self::new(API, REPO, token_from_env())
    }

    pub async fn latest(&self) -> Result<Release> {
        let url = format!("{}/repos/{}/tags?per_page=100", self.api, self.repo);
        let mut rb = self
            .http
            .get(&url)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28");
        if let Some(t) = &self.token {
            rb = rb.bearer_auth(t);
        }
        let resp = rb.send().await?;
        let tags: Vec<Tag> = match resp.status().as_u16() {
            200 => resp.json().await?,
            404 if self.token.is_none() => bail!("repository not visible: it may be private, set GH_TOKEN"),
            404 => bail!("repository not found"),
            s => bail!("GitHub API: HTTP {s}"),
        };
        tags.into_iter()
            .filter_map(|t| SemVer::parse(&t.name).map(|v| (v, t.name)))
            .max_by_key(|(v, _)| *v)
            .map(|(_, tag_name)| Release { tag_name })
            .ok_or_else(|| anyhow::anyhow!("no version tags yet"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testutil::{Mock, ok};

    #[tokio::test]
    async fn picks_highest_version_tag() {
        let m = Mock::start(|r, _| match r.path.as_str() {
            "/repos/o/r/tags" => {
                ok(&json!([{"name": "v0.9.0"}, {"name": "v0.10.1"}, {"name": "nightly"}, {"name": "v0.2.0"}]))
            }
            _ => (404, String::new()),
        })
        .await;
        let u = Updater::new(&m.url, "o/r", Some("tok".into())).unwrap();
        let rel = u.latest().await.unwrap();
        assert_eq!(rel.tag_name, "v0.10.1");
        assert_eq!(m.last("GET", "/repos/o/r/tags").unwrap().header("authorization"), Some("Bearer tok"));
        assert!(rel.is_newer_than(SemVer(0, 9, 9)));
        assert!(!rel.is_newer_than(SemVer(0, 10, 1)));
        assert_eq!(
            rel.build_command(),
            format!("cargo install --locked --git https://github.com/{REPO} --tag v0.10.1")
        );
    }

    #[tokio::test]
    async fn latest_errors() {
        let m = Mock::start(|_, _| (404, String::new())).await;
        let anon = Updater::new(&m.url, "o/r", None).unwrap();
        assert!(anon.latest().await.unwrap_err().to_string().contains("GH_TOKEN"));
        let authed = Updater::new(&m.url, "o/r", Some("t".into())).unwrap();
        assert!(authed.latest().await.unwrap_err().to_string().contains("not found"));
        let m = Mock::start(|_, _| (500, String::new())).await;
        let u = Updater::new(&m.url, "o/r", None).unwrap();
        assert!(u.latest().await.unwrap_err().to_string().contains("500"));
        let m = Mock::start(|_, _| ok(&json!([{"name": "latest"}]))).await;
        let u = Updater::new(&m.url, "o/r", None).unwrap();
        assert!(u.latest().await.unwrap_err().to_string().contains("no version tags"));
    }
}
