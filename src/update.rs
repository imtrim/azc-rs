use std::time::Duration;

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::version::{self, SemVer};

pub const REPO: &str = "imtrim/azc-rs";
const API: &str = "https://api.github.com";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub tag_name: String,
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
    url: String,
}

impl Updater {
    pub fn github() -> Result<Self> {
        Self::new(API, REPO)
    }

    fn new(api: &str, repo: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("azc-rs/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { http, url: format!("{api}/repos/{repo}/releases/latest") })
    }

    pub async fn latest(&self) -> Result<Release> {
        let resp = self
            .http
            .get(&self.url)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .send()
            .await?;
        let release: Release = match resp.status().as_u16() {
            200 => resp.json().await?,
            404 => bail!("no releases yet"),
            403 | 429 => bail!("GitHub limits requests from this address, try again in an hour"),
            s => bail!("GitHub API: HTTP {s}"),
        };
        if SemVer::parse(&release.tag_name).is_none() {
            bail!("unexpected release name: {}", release.tag_name);
        }
        Ok(release)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testutil::{Mock, Req, ok};

    type Answer = fn(&Req, usize) -> (u16, String);

    #[tokio::test]
    async fn reads_latest_release_without_token() {
        let m = Mock::start(|r, _| match r.path.as_str() {
            "/repos/o/r/releases/latest" => ok(&json!({"tag_name": "v0.10.1", "draft": false})),
            _ => (404, String::new()),
        })
        .await;
        let rel = Updater::new(&m.url, "o/r").unwrap().latest().await.unwrap();
        assert_eq!(rel.tag_name, "v0.10.1");
        assert_eq!(m.last("GET", "/repos/o/r/releases/latest").unwrap().header("authorization"), None);
        assert!(rel.is_newer_than(SemVer(0, 9, 9)));
        assert!(!rel.is_newer_than(SemVer(0, 10, 1)));
        assert_eq!(
            rel.build_command(),
            format!("cargo install --locked --git https://github.com/{REPO} --tag v0.10.1")
        );
    }

    #[tokio::test]
    async fn latest_errors() {
        let answers: [(Answer, &str); 4] = [
            (|_, _| (404, String::new()), "no releases"),
            (|_, _| (403, String::new()), "limits requests"),
            (|_, _| (500, String::new()), "500"),
            (|_, _| ok(&json!({"tag_name": "nightly"})), "nightly"),
        ];
        for (answer, needle) in answers {
            let m = Mock::start(answer).await;
            let e = Updater::new(&m.url, "o/r").unwrap().latest().await.unwrap_err().to_string();
            assert!(e.contains(needle), "{e}");
        }
    }
}
