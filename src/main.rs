mod api;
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

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};

use crate::{
    api::{Client, models::Service},
    config::{Config, Site, mask_key},
};

#[derive(Parser)]
#[command(name = "azc", version = version::VERSION, long_version = LONG_VERSION, about = "Terminal dashboard and CLI for Aeza (my.aeza.net)")]
struct Cli {
    #[arg(long, short, global = true, help = "Config profile (default: the active one)")]
    profile: Option<String>,
    #[arg(
        long,
        env = "AEZA_API_KEY",
        global = true,
        hide_env_values = true,
        help = "API key (not saved to the config)"
    )]
    api_key: Option<String>,
    #[arg(
        long,
        env = "AEZA_SITE",
        global = true,
        value_enum,
        help = "Aeza site of the account (default: the profile's one)"
    )]
    site: Option<Site>,
    #[cfg(feature = "demo")]
    #[arg(long, env = "AZC_DEMO", help = "Open the dashboard on a made-up account, without a key and network")]
    demo: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "Open the interactive dashboard (default)")]
    Tui,
    #[command(subcommand, about = "Manage API keys and profiles")]
    Auth(AuthCmd),
    #[command(about = "List services")]
    Services {
        #[arg(long, help = "Print JSON instead of a table")]
        json: bool,
    },
    #[command(about = "Check for a newer version and print the command to install it")]
    Update,
}

const LONG_VERSION: &str = concat!(
    env!("AZC_VERSION"),
    "\ncommit ",
    env!("AZC_COMMIT"),
    "\ndate   ",
    env!("AZC_COMMIT_DATE"),
    "\ntarget ",
    env!("AZC_TARGET")
);

#[derive(Subcommand)]
enum AuthCmd {
    #[command(about = "Save an API key to a profile (prompts for the key)")]
    Login,
    #[command(about = "Show profiles and check the active key")]
    Status,
    #[command(about = "Remove a profile from the config")]
    Logout,
}

fn main() -> Result<()> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();
    #[cfg(feature = "demo")]
    if cli.demo {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        return rt.block_on(tui::run(Config::demo(), config::DEFAULT_PROFILE.into(), Some("demo".into()), false));
    }
    let mut cfg = Config::load()?;
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let env_key = cli.api_key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let profile = cli.profile.unwrap_or_else(|| cfg.default_profile_name());
    cfg.forced_site = cli.site;
    let base = cfg.api_url(&profile);
    let stored_or_env = |cfg: &Config| env_key.clone().or_else(|| cfg.api_key(&profile));

    match cli.cmd.unwrap_or(Cmd::Tui) {
        Cmd::Tui => {
            let from_env = env_key.is_some();
            let key = stored_or_env(&cfg);
            rt.block_on(tui::run(cfg, profile, key, from_env))
        }
        Cmd::Auth(AuthCmd::Login) => {
            let key = match env_key {
                Some(k) => k,
                None => rpassword::prompt_password(format!(
                    "API key from {} for profile «{profile}»: ",
                    cfg.site(&profile).panel()
                ))?
                .trim()
                .to_string(),
            };
            if key.is_empty() {
                bail!("the key is empty");
            }
            let acc = rt.block_on(Client::new(&base, &key)?.account()).context("checking the key")?;
            cfg.set_api_key(&profile, &key);
            cfg.set_site(&profile, cfg.site(&profile));
            cfg.active_profile = Some(profile.clone());
            cfg.save()?;
            println!(
                "OK: {} · balance {} · saved profile «{profile}» → {}",
                acc.display_name(),
                util::money(acc.balance, acc.currency_code()),
                cfg.file().display()
            );
            Ok(())
        }
        Cmd::Auth(AuthCmd::Status) => {
            println!("{}", cfg.file().display());
            if cfg.profiles.is_empty() {
                println!("no profiles — run `azc auth login`");
            }
            for (name, p) in &cfg.profiles {
                let mark = if *name == profile { "*" } else { " " };
                println!("{mark} {name:<16} {:<8} {}", cfg.site(name).host(), mask_key(&p.api_key));
            }
            if let Some(key) = stored_or_env(&cfg) {
                match rt.block_on(Client::new(&base, &key)?.account()) {
                    Ok(a) => println!(
                        "\nkey works: {} ({}), balance {}",
                        a.display_name(),
                        a.email,
                        util::money(a.balance, a.currency_code())
                    ),
                    Err(e) => println!("\nkey rejected: {e}"),
                }
            }
            Ok(())
        }
        Cmd::Auth(AuthCmd::Logout) => {
            if cfg.profiles.remove(&profile).is_none() {
                bail!("no such profile «{profile}»");
            }
            if cfg.active_profile.as_deref() == Some(profile.as_str()) {
                cfg.active_profile = None;
            }
            cfg.save()?;
            println!("removed profile «{profile}»");
            Ok(())
        }
        Cmd::Update => {
            let rel = rt.block_on(update::Updater::github()?.latest())?;
            if rel.is_newer_than(version::current()) {
                println!(
                    "update available: {} → {}\nto update, run:\n  {}",
                    version::VERSION,
                    rel.tag_name,
                    rel.update_command()
                );
            } else {
                println!("up to date {} ({})", version::VERSION, rel.tag_name);
            }
            Ok(())
        }
        Cmd::Services { json } => {
            let Some(key) = stored_or_env(&cfg) else {
                bail!("no API key: run `azc auth login` or set AEZA_API_KEY");
            };
            let list = rt.block_on(Client::new(&base, &key)?.services())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&services_json(&list))?);
            } else {
                print!("{}", services_table(&list));
            }
            Ok(())
        }
    }
}

fn services_json(list: &[Service]) -> Value {
    list.iter()
        .map(|s| {
            json!({
                "id": s.id, "name": s.name, "status": s.status, "ip": s.ip,
                "type": s.type_slug, "product": s.product_title(), "location": s.location_code,
                "price": s.price, "paymentTerm": s.payment_term, "expiresAt": s.expires_at,
                "autoProlong": s.auto_prolong,
            })
        })
        .collect()
}

fn services_table(list: &[Service]) -> String {
    let row = |cols: [&str; 6]| {
        format!(
            "{}  {}  {}  {}  {}  {}\n",
            util::fit(cols[0], 8),
            util::fit(cols[1], 24),
            util::fit(cols[2], 16),
            util::fit(cols[3], 16),
            util::fit(cols[4], 18),
            cols[5]
        )
    };
    let mut out = row(["ID", "Name", "Status", "IP", "Plan", "Paid until"]);
    for s in list {
        out += &row([
            &s.id.to_string(),
            &s.name,
            util::service_status(&s.status).0,
            &s.ip,
            &s.product_title(),
            &util::fmt_date(&s.expires_at),
        ]);
    }
    out
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn sample() -> Vec<Service> {
        serde_json::from_value(json!([
            {"id": 7, "name": "web-1", "status": "active", "ip": "1.2.3.4", "productName": "VIEs-1",
             "price": 45000, "paymentTerm": "month", "expiresAt": "garbage"}
        ]))
        .unwrap()
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
        let cli = Cli::try_parse_from(["azc", "-p", "work", "services", "--json"]).unwrap();
        assert_eq!(cli.profile.as_deref(), Some("work"));
        assert!(matches!(cli.cmd, Some(Cmd::Services { json: true })));
        assert!(matches!(
            Cli::try_parse_from(["azc", "auth", "status"]).unwrap().cmd,
            Some(Cmd::Auth(AuthCmd::Status))
        ));
    }

    #[test]
    fn services_output() {
        let list = sample();
        let v = services_json(&list);
        assert_eq!(v[0]["id"], 7);
        assert_eq!(v[0]["price"], 450.0);
        assert_eq!(v[0]["product"], "VIEs-1");
        let t = services_table(&list);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("ID"));
        assert!(lines[1].contains("web-1") && lines[1].contains("active") && lines[1].ends_with("garbage"));
    }
}
