# Contributing

Bug reports, ideas and pull requests are welcome. For anything larger than a small fix, please
open an issue first so we can agree on the approach.

## Try it without an account

The `demo` feature replaces the network with a made-up account kept in memory. Buttons work,
nothing is sent anywhere and your config is not touched:

```sh
cargo run --features demo -- --demo
```

Release binaries are built without this feature.

## Branches and pull requests

- Development is trunk-based. `main` is the only long-lived branch and is always ready to release.
- Work in a short branch from the latest `main` and delete it when the work is merged or dropped.
- One pull request solves one problem. Discuss large changes in an issue first.
- Titles follow [Conventional Commits](https://www.conventionalcommits.org): `feat: add backup
  schedule`, `fix: keep dates in narrow tables`. Pull requests are squashed, and the title becomes
  the commit message.
- Add user-visible changes to the `Unreleased` section of `CHANGELOG.md`.
- If AI helped, name the tool. You are responsible for every line and answer the review yourself.
- A screenshot from the demo mode is welcome when the interface changes, but not required.

Please follow the [code of conduct](CODE_OF_CONDUCT.md). What to check in the interface is in
[ACCESSIBILITY.md](ACCESSIBILITY.md), and instructions for AI agents are in [AGENTS.md](AGENTS.md).

## Before you open a pull request

You need Rust 1.88 or newer. CI runs the same checks:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked --features demo -- -D warnings
cargo +1.88.0 check --locked --all-targets --features demo
cargo build --locked
cargo test --locked --features demo
```

- Tests talk to a local mock server, never to the real API. Please add one for new behaviour.
- Do not test paid actions on a real account unless you are ready to pay for them.
- Text in the interface is in English.
- Never commit API keys, real IP addresses, domains or account data. Use `*.invalid` names and
  the documentation ranges (`203.0.113.0/24` and similar).

## Layout

```
src/main.rs          start: dashboard or command line
src/cli/             commands, questions, man page and completions
src/config.rs        config file and profiles
src/api/             API client, models, lenient decoding, errors
src/tui/app.rs       state, data sources, auto-refresh
src/tui/actions.rs   actions, forms, confirmations
src/tui/pay.rs       orders, top-ups and other paid flows
src/tui/detail.rs    detail pages
src/tui/settings.rs  settings page
src/tui/keys.rs      keyboard
src/tui/ui/          drawing
src/tui/tests.rs     TUI scenarios against the mock server
src/demo.rs          made-up account (`demo` feature)
src/update.rs        check for a new version
```

The client was written against the [Aéza API v2 docs](https://my.aeza.net/api/v2/docs),
version `a647d5d6`.

## The recording in the README

`docs/demo/record.py` runs a demo build, presses the keys and saves an asciinema file, which
[agg](https://github.com/asciinema/agg) turns into a GIF. The commands are at the top of the script.

## Releases (maintainers)

1. Update `version` in `Cargo.toml` and `Cargo.lock`, the `--tag` in the README's `cargo install`
   command, and rename `Unreleased` in `CHANGELOG.md` to `X.Y.Z - date`.
2. Wait for green CI on `main`.
3. Run the Release workflow by hand on `main`: without a tag it only builds and tests all platforms.
4. Push an annotated tag: `git tag -a vX.Y.Z -m vX.Y.Z && git push origin vX.Y.Z`. The workflow
   builds the binaries, creates the release with the notes from `CHANGELOG.md` and tries `get.sh`.

Published releases and `v*` tags cannot be changed or replaced. To fix a release, publish a new
version.
