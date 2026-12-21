use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::tui::theme::Theme;

pub const DEFAULT_PROFILE: &str = "default";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyMode {
    Arrows,
    Vim,
    #[default]
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icons {
    #[default]
    Nerd,
    Unicode,
}

impl Icons {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nerd => "Nerd Font",
            Self::Unicode => "plain Unicode",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Nerd => Self::Unicode,
            Self::Unicode => Self::Nerd,
        }
    }
}

impl KeyMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Arrows => "arrows",
            Self::Vim => "vim (hjkl)",
            Self::Both => "arrows + vim",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Arrows => Self::Vim,
            Self::Vim => Self::Both,
            Self::Both => Self::Arrows,
        }
    }

    pub const fn arrows(self) -> bool {
        matches!(self, Self::Arrows | Self::Both)
    }

    pub const fn vim(self) -> bool {
        matches!(self, Self::Vim | Self::Both)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub active_profile: Option<String>,
    pub theme: Theme,
    pub keys: KeyMode,
    pub icons: Icons,
    pub streamer_mode: bool,
    pub confirm_quit: bool,
    pub refresh_secs: u64,
    pub base_url: Option<String>,
    pub profiles: BTreeMap<String, Profile>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    #[serde(skip)]
    pub forced_site: Option<Site>,
    #[cfg(feature = "demo")]
    #[serde(skip)]
    pub demo: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            active_profile: None,
            theme: Theme::default(),
            keys: KeyMode::default(),
            icons: Icons::default(),
            streamer_mode: false,
            confirm_quit: true,
            refresh_secs: 30,
            base_url: None,
            profiles: BTreeMap::new(),
            path: None,
            forced_site: None,
            #[cfg(feature = "demo")]
            demo: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub api_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    #[default]
    Net,
    Ru,
}

impl Site {
    pub const ALL: [Self; 2] = [Self::Net, Self::Ru];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Net => "net",
            Self::Ru => "ru",
        }
    }

    pub const fn host(self) -> &'static str {
        match self {
            Self::Net => "aeza.net",
            Self::Ru => "aeza.ru",
        }
    }

    pub const fn panel(self) -> &'static str {
        match self {
            Self::Net => "my.aeza.net",
            Self::Ru => "my.aeza.ru",
        }
    }

    pub const fn api_url(self) -> &'static str {
        match self {
            Self::Net => "https://my.aeza.net/api/v2",
            Self::Ru => "https://my.aeza.ru/api/v2",
        }
    }

    pub fn from_code(code: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.code() == code).unwrap_or_default()
    }

    pub fn of_url(url: &str) -> Option<Self> {
        let url = url.trim().trim_end_matches('/');
        Self::ALL.into_iter().find(|s| s.api_url() == url)
    }
}

impl Config {
    pub fn default_path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("azc-rs").join("config.toml")
    }

    pub fn file(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(Self::default_path)
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let mut cfg: Self = if path.exists() {
            let raw = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
            toml::from_str(&raw).with_context(|| format!("parsing {}", path.display()))?
        } else {
            Self::default()
        };
        cfg.path = Some(path.to_path_buf());
        Ok(cfg)
    }

    #[cfg(feature = "demo")]
    pub fn demo() -> Self {
        let mut cfg = Self { base_url: Some(crate::demo::BASE_URL.into()), demo: true, ..Self::default() };
        cfg.set_api_key(DEFAULT_PROFILE, "demo-0000-0000-0000-not-a-key");
        cfg
    }

    pub fn save(&self) -> Result<()> {
        #[cfg(feature = "demo")]
        if self.demo {
            return Ok(());
        }
        let path = self.file();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let body = toml::to_string_pretty(self).context("serializing config")?;
        let tmp = path.with_extension("toml.tmp");
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).with_context(|| format!("writing {}", tmp.display()))?;
        f.write_all(body.as_bytes())?;
        f.sync_all().ok();
        fs::rename(&tmp, &path).with_context(|| format!("writing {}", path.display()))
    }

    pub fn default_profile_name(&self) -> String {
        self.active_profile
            .clone()
            .filter(|p| self.profiles.contains_key(p))
            .or_else(|| self.profiles.keys().next().cloned())
            .unwrap_or_else(|| DEFAULT_PROFILE.to_string())
    }

    pub fn api_key(&self, profile: &str) -> Option<String> {
        self.profiles.get(profile).map(|p| p.api_key.trim().to_string()).filter(|k| !k.is_empty())
    }

    pub fn site(&self, profile: &str) -> Site {
        self.forced_site
            .or_else(|| self.profiles.get(profile).and_then(|p| p.site))
            .or_else(|| self.base_url.as_deref().and_then(Site::of_url))
            .unwrap_or_default()
    }

    pub fn api_url(&self, profile: &str) -> String {
        match self.base_url.as_deref() {
            Some(url) if Site::of_url(url).is_none() => url.to_string(),
            _ => self.site(profile).api_url().to_string(),
        }
    }

    pub fn set_site(&mut self, profile: &str, site: Site) {
        self.profiles.entry(profile.to_string()).or_default().site = Some(site);
    }

    pub fn set_api_key(&mut self, profile: &str, key: &str) {
        self.profiles.entry(profile.to_string()).or_default().api_key = key.trim().to_string();
    }
}

pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "••••••".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

#[cfg(test)]
pub fn temp_path(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir()
        .join(format!("azc-test-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
        .join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_is_kept_per_profile() {
        let mut cfg = Config::default();
        cfg.set_api_key("old", "k");
        assert_eq!(cfg.api_url("old"), "https://my.aeza.net/api/v2");
        cfg.set_site("ru", Site::Ru);
        assert_eq!(cfg.api_url("ru"), "https://my.aeza.ru/api/v2");
        assert_eq!(cfg.site("old"), Site::Net);

        cfg.base_url = Some("https://my.aeza.ru/api/v2/".into());
        assert_eq!(cfg.site("old"), Site::Ru);
        cfg.set_site("old", Site::Net);
        assert_eq!(cfg.api_url("old"), "https://my.aeza.net/api/v2");

        cfg.forced_site = Some(Site::Ru);
        assert_eq!(cfg.site("old"), Site::Ru);
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("site = \"ru\"") && !text.contains("forced"), "{text}");

        cfg.base_url = Some("http://127.0.0.1:1".into());
        assert_eq!(cfg.api_url("ru"), "http://127.0.0.1:1");
    }

    #[test]
    fn roundtrip_through_file() {
        let path = temp_path("roundtrip");
        let mut cfg = Config::load_from(&path).unwrap();
        assert_eq!(cfg.file(), path);
        cfg.set_api_key("work", "  abcdef1234567890 ");
        cfg.active_profile = Some("work".into());
        cfg.save().unwrap();
        let back = Config::load_from(&path).unwrap();
        assert_eq!(back.api_key("work").as_deref(), Some("abcdef1234567890"));
        assert_eq!(back.default_profile_name(), "work");
        assert_eq!(back.refresh_secs, 30);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn broken_file_is_an_error() {
        let path = temp_path("broken");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "theme = [").unwrap();
        assert!(Config::load_from(&path).is_err());
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn profile_resolution() {
        let mut cfg: Config = toml::from_str("").unwrap();
        assert_eq!(cfg.default_profile_name(), DEFAULT_PROFILE);
        assert!(cfg.api_key(DEFAULT_PROFILE).is_none());
        cfg.set_api_key("b", "x");
        cfg.set_api_key("a", "  ");
        cfg.active_profile = Some("gone".into());
        assert_eq!(cfg.default_profile_name(), "a");
        assert!(cfg.api_key("a").is_none());
        assert!(Config::default_path().ends_with("azc-rs/config.toml"));
    }

    #[test]
    fn old_language_key_is_ignored() {
        let cfg: Config = toml::from_str("language = \"ru\"\nrefresh_secs = 15").unwrap();
        assert_eq!(cfg.refresh_secs, 15);
    }

    #[test]
    fn key_modes() {
        let cfg: Config = toml::from_str("keys = \"vim\"").unwrap();
        assert_eq!(cfg.keys, KeyMode::Vim);
        assert_eq!(Config::default().keys, KeyMode::Both);
        let mut m = KeyMode::Arrows;
        for _ in 0..3 {
            assert!(m.arrows() || m.vim());
            assert!(!m.label().is_empty());
            m = m.next();
        }
        assert_eq!(m, KeyMode::Arrows);
        assert!(!KeyMode::Arrows.vim() && !KeyMode::Vim.arrows());
    }

    #[test]
    fn masks_key() {
        assert_eq!(mask_key("abcdefghijklmnop"), "abcd••••mnop");
        assert_eq!(mask_key("short"), "••••••");
    }
}
