# Changelog

Versions follow [Semantic Versioning](https://semver.org).

## 1.2.1 - 2026-12-25

- Aéza is spelled the same way everywhere in the interface
- README describes exactly which actions ask first and which ask for the name; SECURITY.md covers
  aeza.ru
- CI checks that azc still builds with Rust 1.88

## 1.2.0 - 2026-12-25

- Command line: service details and control (power, rescue, VNC, root password, OS reinstall,
  renewal, auto-renewal, deletion), backups and their schedule, IPv4 and PTR, domains and DNS
  records, SSH keys, operating systems, balance and transactions
- `--json` works for every command that lists something, `--yes` answers questions in scripts
- `azc completions SHELL` and `azc man`; `get.sh` installs the man page and completions
- The dashboard says that it needs a terminal instead of crashing without one

## 1.1.0 - 2026-12-21

- aeza.ru accounts: choose the site next to the API key or with `--site ru`. Every profile keeps its
  own site, and hints and the referral link follow it
- Renewals and backups stop with an error when the API gives no price
- Auto top-up and linking a payment method are confirmed only with `y`
- The API key is never sent along a redirect
- Settings show the site of the current profile
- The update command matches the way azc was installed: `get.sh`, cargo or the release page

## 1.0.1 - 2026-12-21

- The update check reads public releases and no longer looks for a GitHub token
- README explains how to use azc with aeza.ru
- Renewals and paid backups are confirmed only with `y`, like other purchases

## 1.0.0 - 2026-12-21

First public release.

- Servers: status, resources, load charts, power, rescue mode, VNC, reinstall, backups, renewal
- Domains and DNS records, ownership and delegation checks
- Orders, plan upgrades, extra resources and IPv4, paid from the balance
- Balance top-up with a payment link and QR code, auto top-up, referral withdrawals
- Tickets with attachments, notifications, bonuses, SSH keys, API keys, sessions
- Command palette, filter, vim keys, profiles, five themes, streamer mode
- Binaries for Linux and macOS (x86_64 and arm64) and Windows (x64), and the `get.sh` installer
