# Security

## Reporting a vulnerability

Please do not open a public issue. Report it privately through
[GitHub security advisories](https://github.com/imtrim/azc-rs/security/advisories/new) and include:

- the output of `azc --version`;
- what an attacker could do and how to reproduce it.

Remove API keys, passwords and other account data from the report.

Fixes are released for the latest version only.

## What azc keeps and sends

- The API key is stored in plain text in the config file, created with mode 0600 on Linux
  and macOS. Set `AEZA_API_KEY` instead if you do not want it on disk.
- An API key can manage servers and spend the account balance. If it leaks, delete it right
  away on the site it belongs to: my.aeza.net or my.aeza.ru.
- azc talks to the Aéza API (aeza.net or aeza.ru, as the profile says), to GitHub to check for new versions, and to Aéza file storage when
  you attach a file to a ticket. It has no telemetry.
- Card details are never entered in azc.
