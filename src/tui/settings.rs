use super::{
    actions::{self, Action},
    app::{App, Menu, Overlay, UpdateState},
};
use crate::{config, util, version};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    Theme,
    Keys,
    Icons,
    Streamer,
    ConfirmQuit,
    Profile,
    AccountName,
    AccountPassword,
    Site,
    ApiKey,
    Refresh,
    ConfigFile,
    Version,
    Commit,
    CommitDate,
    BinaryHash,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingGroup {
    Interface,
    Connection,
    Account,
    About,
}

impl SettingGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Interface => "INTERFACE",
            Self::Connection => "CONNECTION",
            Self::Account => "ACCOUNT",
            Self::About => "ABOUT",
        }
    }
}

impl Setting {
    pub const fn group(self) -> SettingGroup {
        match self {
            Self::Theme | Self::Keys | Self::Icons | Self::Streamer | Self::ConfirmQuit => SettingGroup::Interface,
            Self::Profile | Self::Site | Self::ApiKey | Self::Refresh | Self::ConfigFile => SettingGroup::Connection,
            Self::AccountName | Self::AccountPassword => SettingGroup::Account,
            Self::Version | Self::Commit | Self::CommitDate | Self::BinaryHash | Self::Update => SettingGroup::About,
        }
    }

    pub const ALL: [Self; 17] = [
        Self::Theme,
        Self::Keys,
        Self::Icons,
        Self::Streamer,
        Self::ConfirmQuit,
        Self::Profile,
        Self::Site,
        Self::ApiKey,
        Self::Refresh,
        Self::ConfigFile,
        Self::AccountName,
        Self::AccountPassword,
        Self::Version,
        Self::Update,
        Self::Commit,
        Self::CommitDate,
        Self::BinaryHash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Keys => "Navigation keys",
            Self::Icons => "Icons",
            Self::Streamer => "Streamer mode",
            Self::ConfirmQuit => "Confirm quit",
            Self::Profile => "Profile",
            Self::Site => "Site",
            Self::ApiKey => "API key",
            Self::Refresh => "Auto-refresh",
            Self::ConfigFile => "Config file",
            Self::AccountName => "Display name",
            Self::AccountPassword => "Password",
            Self::Version => "Version",
            Self::Commit => "Commit",
            Self::CommitDate => "Commit date",
            Self::BinaryHash => "Binary SHA-256",
            Self::Update => "Update",
        }
    }

    pub const fn is_info(self) -> bool {
        matches!(self, Self::Version | Self::Commit | Self::CommitDate | Self::BinaryHash)
    }

    pub fn value(self, app: &App) -> String {
        match self {
            Self::Theme => app.cfg.theme.label().into(),
            Self::Keys => app.cfg.keys.label().into(),
            Self::Icons => app.cfg.icons.label().into(),
            Self::Streamer if app.cfg.streamer_mode => {
                format!("on · hold {}", super::keys::REVEAL_KEY)
            }
            Self::Streamer => "off".into(),
            Self::ConfirmQuit => if app.cfg.confirm_quit { "on" } else { "off" }.into(),
            Self::Profile => app.mask(&app.profile),
            Self::Site => app.site().host().into(),
            Self::ApiKey if app.key_from_env => "from environment".into(),
            Self::ApiKey => app.cfg.api_key(&app.profile).map_or_else(|| "not set".into(), |k| config::mask_key(&k)),
            Self::Refresh if app.cfg.refresh_secs == 0 => "off".into(),
            Self::Refresh => format!("{} sec", app.cfg.refresh_secs),
            Self::ConfigFile => app.mask(&app.cfg.file().display().to_string()),
            Self::AccountName => app.data.account.data.as_ref().map_or_else(
                || "—".into(),
                |a| {
                    if a.profile_name().is_empty() {
                        "not set · Enter — edit".into()
                    } else {
                        app.mask(a.profile_name())
                    }
                },
            ),
            Self::AccountPassword => "Enter — change".into(),
            Self::Version => format!("{} ({})", version::VERSION, version::TARGET),
            Self::Commit => or_dash(version::COMMIT),
            Self::CommitDate => or_dash(&util::fmt_dt(version::COMMIT_DATE)),
            Self::BinaryHash => match &app.binary_hash {
                None => format!("{} computing…", app.spinner()),
                Some(Ok(h)) => h.clone(),
                Some(Err(e)) => e.clone(),
            },
            Self::Update => update_text(app),
        }
    }
}

fn or_dash(s: &str) -> String {
    if s.is_empty() { "—".into() } else { s.into() }
}

pub fn update_text(app: &App) -> String {
    match &app.update {
        UpdateState::Idle => "Enter — check".into(),
        UpdateState::Checking => format!("{} checking…", app.spinner()),
        UpdateState::Latest(tag) => {
            format!("up to date ({tag}) · Enter — check")
        }
        UpdateState::Available(rel) => {
            format!("⬆ {} available · Enter — copy update command", rel.tag_name)
        }
        UpdateState::Failed(err) => format!("{err} · Enter — retry"),
    }
}

pub fn activate(app: &mut App, s: Setting) {
    match s {
        Setting::Theme => {
            let t = app.cfg.theme.next();
            app.set_theme(t);
        }
        Setting::Keys => app.cycle_keys(),
        Setting::Icons => {
            app.cfg.icons = app.cfg.icons.next();
            app.save_config();
        }
        Setting::Streamer => app.toggle_streamer(),
        Setting::ConfirmQuit => {
            app.cfg.confirm_quit = !app.cfg.confirm_quit;
            app.save_config();
        }
        Setting::Profile => {
            let mut items: Vec<(String, Action)> = app
                .cfg
                .profiles
                .keys()
                .map(|p| {
                    let mark = if *p == app.profile { "● " } else { "  " };
                    (format!("{mark}{p}"), Action::SwitchProfile(p.clone()))
                })
                .collect();
            items.push(("+ Add profile".into(), Action::AddProfile));
            app.overlay = Some(Overlay::Menu(Menu { title: "Profiles".into(), items, cursor: 0 }));
        }
        Setting::Site => actions::trigger(app, Action::EditSite),
        Setting::ApiKey => actions::trigger(app, Action::EditApiKey),
        Setting::AccountName => actions::trigger(app, Action::EditAccountName),
        Setting::AccountPassword => actions::trigger(app, Action::ChangeAccountPassword),
        Setting::Refresh => actions::trigger(app, Action::CycleRefresh),
        Setting::Update => match app.update {
            UpdateState::Available(_) => app.copy_update_command(),
            UpdateState::Checking => {}
            _ => app.check_update(),
        },
        Setting::ConfigFile => {
            let v = app.cfg.file().display().to_string();
            actions::copy(app, &v, false);
        }
        Setting::Version | Setting::Commit | Setting::CommitDate | Setting::BinaryHash => {
            let v = s.value(app);
            actions::copy(app, &v, false);
        }
    }
}
