<div align="center">

<img src="docs/logo.svg" alt="azc" width="330">

**Manage your Aéza servers, domains and billing without leaving the terminal**

[![CI](https://github.com/imtrim/azc-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/imtrim/azc-rs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/imtrim/azc-rs?color=fe8019)](https://github.com/imtrim/azc-rs/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/imtrim/azc-rs/total?color=b8bb26)](https://github.com/imtrim/azc-rs/releases)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-d3869b?logo=rust)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-83a598)](#install)
[![License: MIT](https://img.shields.io/github/license/imtrim/azc-rs?color=fabd2f)](LICENSE)

[Install](#install) · [Features](#features) · [Status](#status) · [Keys](#keys) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md)

![azc: overview, a server, an order, billing, a ticket and settings](docs/demo/tour.gif)

*The recording uses a made-up account.*

</div>

azc is an unofficial terminal dashboard (TUI) and small CLI for [Aéza](https://aeza.net), built on
their [API v2](https://my.aeza.net/api/v2/docs). It is one binary with no runtime. The layout is
inspired by [twc-rs](https://github.com/RAprogramm/twc-rs).

```sh
curl -fsSL https://imtrim.github.io/azc-rs/get.sh | sh
```

> [!NOTE]
> azc is not affiliated with or endorsed by Aéza. It connects to **aeza.net** by default. For an
> **aeza.ru** account [choose the site](#aezaru) together with the key.

## Features

**Servers and other services**
- Status, plan, resources, network, credentials and CPU/RAM charts for the last hour
- Restart, power on/off, hard reset, rescue mode, VNC access, root password, OS reinstall
- Backups: create, restore, delete, schedule
- Renewal, auto-renewal, PTR records, main IPv4

**Domains**
- Purchased domains and domains added for DNS hosting
- DNS records, ownership and delegation checks, nameservers

**Money**
- Order servers, web hosting and ISPmanager licenses, upgrade plans, add resources, buy or replace IPv4
- Top up the balance with a payment link and a QR code, auto top-up, saved payment methods
- Transactions, bonuses and promo codes, referral earnings

**Account**
- Support tickets with attachments, notifications, SSH keys, API keys, sessions

**Interface**
- Command palette (`Ctrl+K`), list filter (`/`), arrow and vim navigation
- Several accounts (profiles) and five themes
- Streamer mode that hides names, money, IPs, domains and keys
- Copying works over SSH and in tmux (OSC 52)

## Status

What azc covers in the [Aéza API v2](https://my.aeza.net/api/v2/docs):

| | TUI | CLI |
| --- | --- | --- |
| Service list and details | ✅ Yes | ✅ Yes |
| Power, rescue mode, VNC, password, OS reinstall | ✅ Yes | ✅ Yes |
| CPU and RAM charts | ✅ Yes | ➖ No |
| Backups and their schedule | ✅ Yes | ✅ Yes |
| Renewal and auto-renewal | ✅ Yes | ✅ Yes |
| IPv4, PTR records | ✅ Yes | ✅ Yes |
| Orders, plan upgrades, extra resources | ✅ Yes | ➖ No |
| Domains and DNS records | ✅ Yes | ✅ Yes |
| Domain registration | 📋 Planned | ➖ No |
| Balance and transactions | ✅ Yes | ✅ Yes |
| Top-ups, auto top-up, saved payment methods | ✅ Yes | ➖ No |
| Bonuses, promo codes, referral program, withdrawals | ✅ Yes | ➖ No |
| Support tickets with attachments | ✅ Yes | ➖ No |
| Notifications | ✅ Yes | ➖ No |
| SSH keys | ✅ Yes | ✅ Yes |
| Aéza API keys and sessions | ✅ Yes | ➖ No |
| Several accounts (profiles) | ✅ Yes | ✅ Yes |
| Shell completions and a man page | ➖ No | ✅ Yes |
| aeza.ru accounts | 🚧 Needs testing | 🚧 Needs testing |
| WAF and CDN | 📋 Planned | ➖ No |
| VPN profiles | 📋 Planned | ➖ No |
| Phone number, sign-in with other services, newsletters | 📋 Planned | ➖ No |
| Turning 2FA on or off | ➖ No | ➖ No |
| Gifts, tips, company accounts | ➖ No | ➖ No |

🚧 is in progress, 📋 is planned without a date, ➖ is not planned.

azc is young. Parts of the API are documented loosely, and orders, top-ups and withdrawals have so
far been tested only against a mock server, so start with small amounts. If something looks wrong or
is missing, please [open an issue](https://github.com/imtrim/azc-rs/issues/new/choose).

## Install

**Linux and macOS** (x86_64 and arm64):

```sh
curl -fsSL https://imtrim.github.io/azc-rs/get.sh | sh
```

The script ([get.sh](get.sh)) downloads the latest release, checks its SHA-256 against the one
published by GitHub and installs `azc` to `~/.local/bin`. Set `AZC_INSTALL_DIR` to use another
directory. To read the script before running it:

```sh
curl -fsSL https://imtrim.github.io/azc-rs/get.sh -o get.sh
less get.sh
sh get.sh
```

**Windows** (x64, PowerShell):

```powershell
curl.exe -fL https://github.com/imtrim/azc-rs/releases/latest/download/azc-x86_64-pc-windows-msvc.exe -o azc.exe
.\azc.exe
```

**By hand:** all binaries are on the [releases page](https://github.com/imtrim/azc-rs/releases/latest).
They have no dependencies. The macOS and Windows ones are not signed, so the system may warn you if
you download them with a browser.

**From source** (Rust 1.88 or newer):

```sh
cargo install --locked --git https://github.com/imtrim/azc-rs --tag v1.2.0
```

Without `--tag` it builds the latest code from `main` instead of a release.

azc is developed on Linux. On macOS and Windows it is built and tested automatically but has seen
little real use.

Group icons need a [Nerd Font](https://www.nerdfonts.com). Without one, switch
Settings → Icons to plain Unicode.

## API key

Create a key in the API section of [my.aeza.net](https://my.aeza.net) or
[my.aeza.ru](https://my.aeza.ru), then use any of these:

```sh
azc                       # asks for the key on the first run
azc auth login            # save the key to the default profile
azc -p work auth login    # save a key to another profile
AEZA_API_KEY=... azc      # use a key without saving it
azc auth status           # list profiles and check the key
```

The config is `~/.config/azc-rs/config.toml` (`~/Library/Application Support/azc-rs/` on macOS,
`%APPDATA%\azc-rs\` on Windows). It holds the key in plain text. On Linux and macOS it is readable
only by you (mode 0600).

### aeza.ru

aeza.net and aeza.ru are separate sites with separate accounts and keys, but their API is the same.
Choose the site next to the key in the dashboard, or name it in the command line:

```sh
azc --site ru auth login          # save an aeza.ru key
azc -p ru --site ru auth login    # keep it in a separate profile
AEZA_SITE=ru AEZA_API_KEY=... azc # use a key without saving it
```

Every profile remembers its site. aeza.ru has not been tested with a real account yet, so please
[report](https://github.com/imtrim/azc-rs/issues) anything that looks wrong.

## Command line

Every command takes a service, domain, backup or key by name or by ID. `--json` prints JSON for
scripts, and `azc help COMMAND` lists all options.

```sh
azc services                          # table of services
azc service show web-1                # details of one service
azc service restart web-1             # also start, stop, rescue, vnc, password, reinstall, delete
azc service renew web-1 --term month  # renew from the balance
azc service auto-renew web-1 off
azc backup list web-1                 # also create, restore, delete, enable, disable
azc backup schedule web-1 --every week --day sunday --keep 3
azc ip list web-1                     # also ptr and main
azc domain list                       # also add, delete, verify, delegation, ns
azc dns add example.com A www 203.0.113.10 --ttl 300
azc dns set example.com 41 --content 203.0.113.11
azc ssh-key add laptop ~/.ssh/id_ed25519.pub
azc os                                # systems and recipes for reinstalling
azc balance
azc transactions --limit 50
azc update                            # check for a new version
```

Commands that change a server, charge the balance or delete something ask first, like the dashboard.
Paid ones show the price and stop if Aéza gives none. In scripts add `--yes` to answer for you:
without a terminal and without `--yes` such commands refuse. `service password` and `service
reinstall` print the new root password, or read one with `--password-stdin`.

### Completions and the manual

`get.sh` installs the man page and the completions for bash, zsh and fish into `~/.local/share`.
After a manual install, or for PowerShell and elvish:

```sh
azc man > ~/.local/share/man/man1/azc.1
azc completions bash > ~/.local/share/bash-completion/completions/azc
azc completions zsh > ~/.local/share/zsh/site-functions/_azc   # and fpath+=(~/.local/share/zsh/site-functions)
azc completions fish > ~/.config/fish/completions/azc.fish
azc completions powershell >> $PROFILE
```

If `man azc` finds nothing, add `~/.local/share/man` to `MANPATH`.

## Keys

| Key | Action |
|---|---|
| `↑↓←→` / `hjkl` | move |
| `Home` `End` / `g` `G` | first / last |
| `Enter` | open or run |
| `Esc` | back |
| `a` | actions menu |
| `n` | new: order, top-up, SSH key, ticket, DNS record |
| `y` | copy |
| `s` | show or hide passwords |
| `v` (hold) | reveal what streamer mode hides |
| `/` | filter the list |
| `Ctrl+K` | command palette |
| `r` | refresh |
| `t` | next theme |
| `L` | event log |
| `?` | all keys |
| `q` | quit (`Ctrl+C` quits without asking) |

In forms: `Tab` moves between fields, `←→` and space choose, `Ctrl+S` submits,
`Ctrl+G` generates a password, `Ctrl+R` shows it.

## Safety

- Restarting, powering off, rescue mode, a new root password, deleting a backup, a DNS record or an
  SSH key and other changes ask y/N first. Powering on and switching auto-renewal happen right away.
- Reinstalling, restoring a backup and deleting a service, a domain or an API key ask you to type
  its name.
- The command line asks the same questions in the terminal. `--yes` answers them for scripts.
- Purchases are paid from the account balance. The price is always shown first, and only `y`
  confirms. Auto top-up and linking a card also need `y`. Without a price from Aéza nothing is bought.
- A failed purchase is never repeated automatically.
- azc never asks for card details: you pay on the payment page.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). To report a vulnerability, see [SECURITY.md](SECURITY.md).
Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE)
