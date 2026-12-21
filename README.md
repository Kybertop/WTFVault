# WTFVault

Cloud-synced World of Warcraft settings manager and companion addon built with **Rust**, **Tauri v2**, **Svelte 5**, and **Tailwind CSS v4**.

## Key Features (v0.2.0)

- **Fast Chunked & Resumable Cloud Sync** — Packs snapshots into deterministic `.tar.zst` bundles split into 8 MiB chunks with SHA-256 verification, unchanged-snapshot fast-path, and automatic resume checkpoints.
- **Pluggable Cloud Providers** — Native **MEGA** (20 GB free, email + password + optional 2FA stored in Windows Credential Manager), **Google Drive** (OAuth 2.0 PKCE), and **Local Folder** sync.
- **Optional Client-Side E2EE** — `Argon2id` key derivation + `XChaCha20-Poly1305` encryption before upload.
- **5 Non-Negotiable Safety Guards** — Empty Account Guard, WoW Process Lock Guard, Atomic Restore with 1-Click Rollback + Blizzard Server-Sync CVar Handoff, 3-Way Conflict Detection, and Rollback Retention.
- **Granular Backup Scope & Main Account** — Choose what to back up (Addon Settings, AddOn Files, WoW Settings, Keybinds & Macros, Character Data) and pin a main account.
- **Main Character Template & Character Management** — Search, sort, and group characters by realm; view ilvl, gold, class, faction, and inactivity; copy settings between characters or auto-apply a Main Character Template to new alts; safely delete stale/ghost character folders with automatic pre-delete rollback.
- **Dedicated Installed AddOns View** — Search and filter Public vs Custom addons and inspect SavedVariables in the Lua AST tree.
- **Lightweight System Tray Daemon** — Destroys WebView2 when closed to tray, keeping only the pure-Rust watcher running in the background.
- **Auto-Installed Companion Addon (Retail Midnight 12.1.7)** — Automatically installs/updates `Interface\AddOns\WTFVault` (`## Interface: 120107`) on startup.

## Project Layout

- `addon/WTFVault/` — Retail **Midnight 12.1.7** companion addon (account integrity header, character metadata including gold/ilvl/guild/zone, `C_AddOns` manifest, Edit Mode layouts, Talent loadouts, active profiles, `/wv setmain`).
- `crates/wtfvault-core/` — Pure Rust sync engine (zero GUI dependencies): `wow/`, `lua_parser/`, `storage/`, `safety/`, `cloud/`.
- `app/` — Tauri v2 desktop application (`src-tauri/`) + Svelte 5 dark-mode UI (`src/`).

## Quickstart (Windows Portable Release)

1. Download `WTFVault.exe` (or `WTFVault-v0.2.0-windows-x64-portable.zip`) from the [Releases](../../releases) page.
2. Double-click `WTFVault.exe` — no installation required (requires Windows 10/11 with Microsoft Edge WebView2 Runtime).
3. All configuration, rollbacks, and sync checkpoints are stored cleanly in `%LOCALAPPDATA%\kybertop\WTFVault`.

## Building from Source on Windows

### Prerequisites
- Rust toolchain (`rustup`, MSRV 1.85+) + MSVC Build Tools (Visual Studio Build Tools with C++ workload)
- Node.js 20+ and npm

### 1. Run Core Automated Tests
```powershell
cargo test --workspace
```

### 2. Build Frontend
```powershell
cd app
npm install
npm run build
```

### 3. Build Standalone Release Binary (Embedded UI)
```powershell
cd app/src-tauri
cargo build --release --features custom-protocol
```
The standalone executable is output to `app/src-tauri/target/release/wtfvault-app.exe`.
