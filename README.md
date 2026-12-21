<div align="center">

# Zenith

**Local-first screen time tracking, app limits, and focus sessions for Linux and Windows.**

[![Version](https://img.shields.io/badge/version-0.2.6-blue.svg)](https://github.com/AzlanEh/zenith/releases)
[![CI](https://github.com/AzlanEh/zenith/actions/workflows/ci.yml/badge.svg)](https://github.com/AzlanEh/zenith/actions/workflows/ci.yml)
[![Release](https://github.com/AzlanEh/zenith/actions/workflows/release.yml/badge.svg)](https://github.com/AzlanEh/zenith/actions/workflows/release.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-lightgrey.svg)](#install)

[Features](#features) · [Screenshots](#screenshots) · [Install](#install) · [Usage](#usage) · [Architecture](#architecture) · [Development](#development)

<img src="public/screenshots/Dashboard.png" alt="Zenith dashboard showing daily screen time and app usage breakdown" width="900" />

</div>

---

Zenith tracks active window usage on your machine and stores every session in a local SQLite database. You get screen time analytics, daily app limits, scheduled focus sessions, and Pomodoro break reminders with no account, no cloud sync, and no external telemetry.

## Why Zenith

- **Local data ownership.** All usage records stay in `$XDG_DATA_HOME/zenith/zenith.db` with automatic 90-day retention and one-click CSV or JSON export.
- **Native OS integration.** Tracks active windows on Linux (Hyprland, Sway, X11) and Windows (Win32), with XDG/Flatpak/Snap and UWP app discovery.
- **Hard enforcement when you need it.** App limits and focus sessions can terminate blocked processes or match window titles, with optional 5, 10, or 15 minute emergency access.
- **Lightweight desktop binary.** Built with Rust, Tauri 2, and React 19, running in the background via systemd, XDG autostart, or the Windows Registry.

## Features

### Usage tracking and analytics

- **Automatic session telemetry.** Logs active window time with idle detection and session deduplication.
- **4-week history navigation.** Explore daily and weekly screen time trends across up to 30 days.
- **Categories and goals.** Group applications into categories such as Work, Social, or Entertainment, and track daily screen time targets.
- **Data export and wipe.** Export usage history to CSV or JSON for any date range, or clear local records with explicit `DELETE` confirmation.

### Focus and limits

- **Daily app limits.** Set per-app time budgets with warning notifications and optional hard blocking.
- **Focus Mode.** Block distracting apps on demand or on a recurring schedule, with an emergency bypass timer when urgent access is needed.
- **Break reminders.** Configurable Pomodoro-style break timers with Do Not Disturb controls.
- **Single instance lock.** Prevents duplicate background processes using `tauri-plugin-single-instance`.

### Desktop experience

- **System tray and background mode.** Start headless on login and control Zenith from the tray menu.
- **Monochrome design system.** Light and dark themes built with OKLCH colors, zero border radius, and `Inter`, `Newsreader`, and `Geist Mono` typography.
- **Keyboard navigation.** Switch views and refresh telemetry without leaving the keyboard.

## Screenshots

| Analytics | Focus Mode |
| --- | --- |
| ![Analytics view](public/screenshots/Analytics.png) | ![Focus Mode view](public/screenshots/Focus-mode.png) |

| Settings | Dashboard |
| --- | --- |
| ![Settings view](public/screenshots/Settings.png) | ![Dashboard view](public/screenshots/Dashboard.png) |

## Install

### Prebuilt binaries

Download installers and packages for Linux and Windows from [GitHub Releases](https://github.com/AzlanEh/zenith/releases).

### Arch Linux (AUR)

Install the `zenith` package with an AUR helper:

```bash
yay -S zenith
```

Or using `paru`:

```bash
paru -S zenith
```

### Build from source

#### Prerequisites

- [Node.js](https://nodejs.org/) v18 or later
- [Rust](https://www.rust-lang.org/tools/install) stable toolchain
- Linux system libraries:

```bash
# Ubuntu / Debian
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev

# Arch Linux
sudo pacman -S webkit2gtk-4.1 base-devel curl wget file xdotool openssl libayatana-appindicator librsvg
```

#### Build steps

```bash
git clone https://github.com/AzlanEh/zenith.git
cd zenith
npm install
```

Run in development mode:

```bash
npm run tauri dev
```

Build a release bundle into `src-tauri/target/release/bundle/`:

```bash
npm run tauri build
```

## Usage

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` | Open Dashboard |
| `Ctrl+2` | Open History |
| `Ctrl+3` | Open Goals |
| `Ctrl+4` | Open App Limits |
| `Ctrl+5` | Open Settings |
| `Ctrl+R` | Refresh usage data |

### Common workflows

1. **Set an app limit.** Open **App Limits** (`Ctrl+4`), click **Add New Limit**, select an app or enter its name, set a daily duration, and toggle **Hard Block** if you want Zenith to close the app at the limit.
2. **Start a focus session.** Open **Focus Mode** from the sidebar, add apps to the block list, and start an immediate or scheduled session.
3. **Export your history.** Open **Settings** (`Ctrl+5`), scroll to **Export Data**, pick a date range, choose CSV or JSON, and save to a new file path.

## Architecture

```text
zenith/
├── src/                        # React 19 + TypeScript frontend
│   ├── components/             # UI primitives (shadcn/ui) and feature views
│   ├── hooks/                  # Custom hooks (dark mode, periodic refresh)
│   ├── pages/                  # Route-level page components
│   ├── queries/                # TanStack Query v5 hooks
│   ├── services/               # Typed Tauri invoke wrappers
│   ├── store/                  # Zustand UI state store
│   ├── types/                  # Shared TypeScript definitions
│   └── utils/                  # Logger and formatting helpers
├── src-tauri/src/              # Rust + Tauri 2 backend
│   ├── app_scanner/            # Linux (XDG/Flatpak/Snap) and Windows (UWP/Start Menu) scanners
│   ├── commands/               # Tauri command handlers (usage, focus, goals, limits, system)
│   ├── database/               # SQLite queries, usage aggregation, limits, and notes
│   ├── tracker/                # Active window polling, idle detection, and process blocking
│   ├── autostart.rs            # Systemd, XDG, and Windows Registry autostart
│   ├── break_reminder.rs       # Pomodoro break timer
│   ├── focus_mode.rs           # Focus session scheduler and state
│   ├── goals.rs                # Daily goals and achievement tracking
│   ├── lib.rs                  # App setup, single-instance lock, and state wiring
│   ├── migrations.rs           # SQLite schema migrations and deduplication
│   ├── tray.rs                 # System tray icon and menu events
│   └── window_tracker.rs       # Hyprland, Sway, X11, and Win32 window detection
├── e2e/                        # Playwright end-to-end tests
└── pkg/                        # AUR PKGBUILD and desktop entry files
```

### Tech stack

- **Frontend:** React 19, TypeScript, Tailwind CSS v4, shadcn/ui, Recharts, TanStack Query v5, Zustand
- **Backend:** Rust, Tauri 2, `rusqlite` (SQLite), `active-win-pos-rs`, `user-idle`, `tracing`
- **Testing:** Vitest, Testing Library, Playwright, Cargo test

## Development

Run checks locally before opening a pull request:

```bash
npm run dev           # Start Vite dev server on port 1420
npm run typecheck     # Run TypeScript compiler check
npm run lint          # Run ESLint on src/
npm run test:run      # Run Vitest unit tests
npm run test:e2e      # Run Playwright E2E tests
```

Run Rust checks in `src-tauri/`:

```bash
cd src-tauri
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```

## Contributing

Contributions are welcome. Read [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) for branch conventions, commit hooks, and pull request guidelines.

## License

Zenith is released under the [MIT License](LICENSE).

## Acknowledgments

- [Tauri](https://tauri.app/) for the desktop runtime
- [shadcn/ui](https://ui.shadcn.com/) for the component primitives
- [Recharts](https://recharts.org/) for chart rendering
- [Lucide](https://lucide.dev/) for iconography
