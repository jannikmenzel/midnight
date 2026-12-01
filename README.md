<div align="center">

<img src="src-tauri/icons/app-icon.png" alt="Midnight" width="112" />

# Midnight

**Local bookkeeping for freelancers in Germany.**

[![CI](https://github.com/jannikmenzel/midnight/actions/workflows/ci.yml/badge.svg)](https://github.com/jannikmenzel/midnight/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/jannikmenzel/midnight?include_prereleases&sort=semver)](https://github.com/jannikmenzel/midnight/releases) [![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE) [![Platform: macOS, Windows, Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey.svg)](#installation)
<br />
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB.svg?logo=tauri&logoColor=white)](https://tauri.app) [![Rust](https://img.shields.io/badge/Rust-1.95-000000.svg?logo=rust)](https://www.rust-lang.org) [![React 18](https://img.shields.io/badge/React-18-61DAFB.svg?logo=react&logoColor=black)](https://react.dev) [![TypeScript](https://img.shields.io/badge/TypeScript-5-3178C6.svg?logo=typescript&logoColor=white)](https://www.typescriptlang.org) [![SQLite](https://img.shields.io/badge/SQLite-local-003B57.svg?logo=sqlite&logoColor=white)](https://www.sqlite.org) [![MCP](https://img.shields.io/badge/MCP-server-8A2BE2.svg)](#mcp-server)

</div>

Midnight handles invoices, expenses, time tracking and the tax estimate without a cloud account. It is the bookkeeping sibling of [Midas](https://github.com/jannikmenzel/midas).

<img src="docs/screenshots/overview.webp" alt="Midnight overview with income, expenses, cash flow chart, tax forecast and outstanding invoices" />

## Features

| Area | What it covers |
| --- | --- |
| Overview | Income, expenses, profit and open items for the selected period, unbilled time |
| Income & expenses | Paid invoices as income, expenses with receipts, extracting name, amount and date from PDF receipts, CSV export |
| Categories | Custom expense categories, pre-filled with typical items for the German EÜR (cash-basis profit statement) |
| Invoices | Number sequences, line items, VAT and discounts, small business scheme under § 19 UStG, PDF export via LaTeX, e-invoices (ZUGFeRD/Factur-X EN 16931 and XRechnung 3.0), duplicating, saved products |
| Customers | Customer and order numbers, revenue and tracked time per customer, archive |
| Time tracking | Projects with hourly rate, budget or fixed price, timer, manual entries, billing unbilled time as a draft invoice, timesheet export |
| Vault | Document storage with document type, customer and tags, full-text search in PDF text |
| Reports | Monthly trend, margin, categories, forecast for the next three months |
| Tax | Annual income tax estimate: self-employment, employment, home office allowance, volunteering, health insurance, special expenses, hints on deadlines and limits, ZIP export with profit statement, lists, invoices and receipts |
| Other | App lock with PIN and Touch ID, sync between devices through a WebDAV folder on your own NAS, MCP server for Claude and other AI assistants, ⌘K / Ctrl+K search, notifications, background jobs every 15 minutes, light and dark theme, English and German UI |

## Screenshots

| | |
| --- | --- |
| ![Invoices](docs/screenshots/invoices.webp) | ![Invoice editor](docs/screenshots/invoice-editor.webp) |
| **Invoices** - status totals and all invoices at a glance | **Invoice editor** - line items from tracked time, VAT and totals |
| ![Time tracking](docs/screenshots/time-tracking.webp) | ![Income and expenses](docs/screenshots/income-expenses.webp) |
| **Time tracking** - running timer, weekly limit and project budgets | **Income & expenses** - paid invoices and expenses with categories |
| ![Reports](docs/screenshots/reports.webp) | ![Tax forecast](docs/screenshots/tax-forecast.webp) |
| **Reports** - income per hour, payment behaviour and year comparison | **Tax forecast** - expected payment, what to set aside and income until year end |

All screenshots show fictional demo data.

## Installation

All downloads are on [Releases](https://github.com/jannikmenzel/midnight/releases).

- **macOS:** open the `.dmg` for Apple Silicon (`aarch64`) or Intel (`x64`) and drag Midnight into **Applications**. The app is not notarized, so allow it once under **System Settings / Privacy & Security / Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/Midnight.app`.
- **Windows:** run the `x64-setup.exe`. It installs for the current user without admin rights. The installer is not signed, so click **More info / Run anyway** if SmartScreen warns.
- **Linux:** make the `.AppImage` executable with `chmod +x`, or install the `.deb` with `sudo apt install ./Midnight_*_amd64.deb`. Prefer the `.deb` for the MCP server, because the AppImage runs from a different path on every start.

Invoices and timesheets are typeset with LaTeX, so PDFs need `xelatex`: [MacTeX](https://www.tug.org/mactex/) on macOS, [MiKTeX](https://miktex.org/) or TeX Live on Windows, `sudo apt install texlive-xetex texlive-latex-extra texlive-lang-german` on Debian or Ubuntu.

Midnight offers new versions from GitHub Releases by itself. This can be turned off in **Settings / General / Updates**. The menu bar timer and Touch ID are only available on macOS.

## Privacy and data

Midnight has no account, no server and no tracking. Your data lives in the data folder: `~/Library/Application Support/app.midnight/` on macOS, `%APPDATA%\app.midnight\` on Windows and `~/.local/share/app.midnight/` on Linux. It holds the database `midnight.db` and the `files/` folder with receipts, invoice PDFs and documents. Back up this folder.

Midnight only goes online for:

- **Updates:** a check on GitHub Releases.
- **Sync:** off by default. Midnight copies the database and the `files/` folder to a WebDAV folder you choose under **Settings / Data / Sync**, for example on your NAS, and asks which version to keep when both sides changed. Use a server user limited to that folder, and a VPN instead of an open port for access from outside.

Passwords are kept in the secure storage of the system. The optional app lock uses a 5-digit PIN plus Touch ID, applies to each device on its own and cannot be reset when the PIN is forgotten.

## MCP server

`midnight-mcp` offers the app's features as MCP tools for Claude and other AI assistants. It reads and writes the same database, also while the app is closed. Only draft invoices can be changed or deleted through it, and resetting all data is only possible inside the app. **Settings / General / MCP server** shows the path of the server, can limit access to reading and can keep customer data out of every result. On macOS:

```bash
claude mcp add midnight -- /Applications/Midnight.app/Contents/MacOS/midnight-mcp
```

## Contributing

Contributions are welcome. Setup, checks and releases are described in [CONTRIBUTING.md](CONTRIBUTING.md), notable changes in [CHANGELOG.md](CHANGELOG.md). Please never attach real invoices, receipts or tax data to issues.

## License

Copyright (c) 2026 Jannik Menzel. Licensed under AGPL-3.0, see `LICENSE`.

- **Postal codes:** the offline postcode and town suggestions use data from [GeoNames](https://www.geonames.org/), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) (see `src-tauri/data/README.md`).
- **Interface fonts:** Hedvig Letters Serif and JetBrains Mono, licensed under the [SIL Open Font License 1.1](https://openfontlicense.org).
- **LaTeX template fonts:** Inter, Poppins and JetBrains Mono in `src-tauri/templates/Fonts/`, licensed under the [SIL Open Font License 1.1](https://openfontlicense.org).
- **Libraries:** all Rust crates and npm packages shipped with the app are listed with their licenses in `THIRD_PARTY_NOTICES.txt`, which is bundled with the app.

## Acknowledgements

Midnight was inspired by [Midday](https://github.com/midday-ai/midday). Thanks to the Midday team for sharing their work as open source.
