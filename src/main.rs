mod api;
mod cli;
mod clipboard;
mod config;
#[cfg(feature = "demo")]
mod demo;
#[cfg(test)]
mod testutil;
mod tui;
mod update;
mod util;
mod version;

use std::io::IsTerminal;

use anyhow::{Result, bail};
use clap::Parser;

use crate::{
    cli::{Cli, Cmd},
    config::Config,
};

fn main() -> Result<()> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();
    match &cli.cmd {
        Some(Cmd::Completions { shell }) => {
            cli::completions(*shell, &mut std::io::stdout());
            return Ok(());
        }
        Some(Cmd::Man) => return Ok(cli::man_page(&mut std::io::stdout())?),
        _ => {}
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    #[cfg(feature = "demo")]
    if cli.demo {
        return rt.block_on(tui::run(Config::demo(), config::DEFAULT_PROFILE.into(), Some("demo".into()), false));
    }
    let mut cfg = Config::load()?;
    if matches!(cli.cmd, None | Some(Cmd::Tui)) {
        if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
            bail!("the dashboard needs a terminal; in scripts use commands such as `azc services`, see `azc help`");
        }
        let profile = cli.profile.clone().unwrap_or_else(|| cfg.default_profile_name());
        cfg.forced_site = cli.site;
        let env_key = cli.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
        let from_env = env_key.is_some();
        let key = env_key.or_else(|| cfg.api_key(&profile));
        return rt.block_on(tui::run(cfg, profile, key, from_env));
    }
    rt.block_on(cli::run(cli, cfg, &mut cli::Terminal))
}
