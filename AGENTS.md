# Instructions for AI agents

azc is an unofficial terminal dashboard (TUI) and CLI for Aéza, written in Rust with ratatui.
It works with real servers and real money, so be careful with anything that sends requests.

## Checks

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked --features demo -- -D warnings
cargo +1.88.0 check --locked --all-targets --features demo
cargo test --locked --features demo
```

- All four must pass. Rust 1.88 is the minimum version, and CI checks it.
- Do not claim that something works if you have not run it. Say what was not checked.

## Never

- Call the real Aéza API, or use a real API key, in tests or while developing. Use the mock server
  or `cargo run --features demo -- --demo`.
- Commit keys, real IP addresses, domains or account data.
- Add telemetry, or requests to services other than Aéza and GitHub.
- Ask for card details in azc. Payment happens on the payment page.

## Stop and ask a human first

- before adding a dependency;
- before changing the config format or removing a feature;
- before changing anything in the payment flow;
- when the task can be understood in more than one way.

## Workflow

Development is trunk-based:

- `main` is the only long-lived branch and is always ready to release.
- Start a branch from the latest `main` and keep it short: a day or two, one topic.
- Hide unfinished work: keep it out of the interface or behind a cargo feature.
- Delete the branch when its work is merged or dropped, locally and on GitHub.
- Never force-push or rewrite `main`.

## Changes

- Change only what the task needs. No side refactoring, renaming or reformatting.
- For a bug, first write a test that fails because of it, then fix it.
- New behaviour needs a test.
- Add user-visible changes to the `Unreleased` section of `CHANGELOG.md`.

## Commits and pull requests

- Use [Conventional Commits](https://www.conventionalcommits.org) in English:
  `feat: add backup schedule`, `fix: keep dates in narrow tables`.
- Discuss large changes in an issue before writing code.
- One pull request solves one problem. Put unrelated fixes in another one.
- Pull requests are squashed, and the title becomes the commit message, so it follows the same format.
- Describe what changed, why, and how it was checked.
- Say that AI helped and which tool was used. A human must read every line, run the checks and answer
  the review.
- A screenshot from the demo mode is welcome when the interface changes, but not required.
- Do not merge pull requests, push tags, publish releases or change repository settings. Only the
  maintainer does that.

## Money

- Show the price before the user confirms. If the API gives no price, buy nothing.
- Everything that charges the balance or withdraws money is confirmed with `y`, never with Enter.
  Add new operations of this kind to `Op::moves_money`.
- Only GET requests may be retried. After an unclear error, tell the user to check Billing.
- The API uses minor units (cents, kopecks). Convert with `de::money` and `to_minor`.

## Code

- No comments in Rust code: use clear names and small functions.
- Decode API answers leniently with the helpers in `src/api/de.rs`. The API docs are not always
  exact: https://my.aeza.net/api/v2/docs
- Reinstalling, restoring a backup and deleting a service require typing its name.
- CLI commands are in `src/cli/`. A command that changes something asks with `confirm`, or
  `confirm_name` for destructive ones; `--yes` skips the question. Paid commands show the price and
  stop without one. Tests are in `src/cli/tests.rs`.
- TUI scenarios are in `src/tui/tests.rs`: `harness(routes)` starts the mock server, `h.key(..)`
  presses keys, `h.screen()` returns the text on the screen.

## Interface

- All text is in English, short and plain. The header says "Aéza".
- Icons belong to sidebar groups. Tabs have only a dot.
- aeza.net and aeza.ru share one API. Take hosts and links from `Site`, never hard-code them.
- Never show a state by color alone. See [ACCESSIBILITY.md](ACCESSIBILITY.md).
- Everything must work from the keyboard. Add new keys to the help screen and the README.
- Tables must stay readable at 80 columns: hide less important columns, do not cut names, IP
  addresses and dates.
- Streamer mode must hide names, money, addresses, domains and keys on every new screen.

## Demo

- `src/demo.rs` is compiled only with the `demo` feature. Release binaries must not contain it.
- Keep it obviously fake: the DEMO label, IP addresses with parts above 255, `*.invalid` domains,
  prices in euros.
- When you add an API call, add an answer for it in the demo too.
- `docs/demo/tour.gif` is recorded with `docs/demo/record.py`. Keep it under 2 MB.

## Repository

- Documentation is in English only.
- Keep CI to one simple job. Platform builds belong to the Release workflow.
- If release file names change, update `get.sh`, the README and `release.yml` together.

The code layout is in [CONTRIBUTING.md](CONTRIBUTING.md).
