<div align="center">

# WTFVault

**Fast, safe cloud sync & profile manager for World of Warcraft Retail (`WTF/`, SavedVariables & AddOns).**

[![Latest Release](https://img.shields.io/github/v/release/Kybertop/WTFVault?style=for-the-badge&color=5B8DEF&label=Release)](https://github.com/Kybertop/WTFVault/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Kybertop/WTFVault/total?style=for-the-badge&color=22C55E&label=Downloads)](https://github.com/Kybertop/WTFVault/releases)
[![Stars](https://img.shields.io/github/stars/Kybertop/WTFVault?style=for-the-badge&color=F59E0B&label=Stars)](https://github.com/Kybertop/WTFVault/stargazers)
[![Last Commit](https://img.shields.io/github/last-commit/Kybertop/WTFVault?style=for-the-badge&color=8B5CF6&label=Last%20Updated)](https://github.com/Kybertop/WTFVault/commits/main)
[![Top Language](https://img.shields.io/github/languages/top/Kybertop/WTFVault?style=for-the-badge&color=E45735)](https://github.com/Kybertop/WTFVault)

![WoW Retail](https://img.shields.io/badge/WoW%20Retail-Midnight%2012.1.7-161920?style=flat-square&logoColor=white)
![Platform](https://img.shields.io/badge/Platform-Windows%20x64-161920?style=flat-square)
![Sync Mode](https://img.shields.io/badge/AddOns%20Sync-Hybrid%20%7C%20Full%20Mirror-161920?style=flat-square)
![Stack](https://img.shields.io/badge/Built%20with-Tauri%20v2%20%C2%B7%20Rust%20%C2%B7%20Svelte%205-161920?style=flat-square)

[Download Latest Release](https://github.com/Kybertop/WTFVault/releases/latest) · [Report Bug](https://github.com/Kybertop/WTFVault/issues)

</div>

---

## Switching PCs

See the [0.10.0 guide and release notes](CHANGELOG.md). Compare before launching WoW on another PC. Wait for the upload to finish before switching computers.

## Features

- **Fast Bundled & Resumable Sync** — Packs `WTF/` & `SavedVariables` into compressed 8 MB `.tar.zst` chunks with checkpoint resume, unchanged-snapshot skipping, live progress bar (`%`, `MB/s`, ETA), and optional end-to-end encryption (`Argon2id` + `XChaCha20-Poly1305`).
- **Simple Cloud Storage** — Built-in **MEGA** (20 GB free, email + password), **Google Drive**, or **Local Folder** sync. Credentials stay in Windows Credential Manager.
- **Hybrid AddOns Sync** — Tracks public addons via lightweight manifest while backing up custom/local addons and custom media in full (or toggle Full Mirror).
- **Sync safeguards** — WoW Process Lock (`Wow.exe`), Empty/Shrunk Account Guard, verified staging, and 1-click automatic **Rollbacks** before every restore or cleanup.
- **Character Search & Ghost Cleanup** — Search hundreds of characters by name, realm, class, spec, guild, or zone, and safely remove stale/deleted character folders with automatic pre-delete rollback.
- **Main Character Templates** — Clone per-character files, AceDB/ElvUI `profileKeys`, Edit Mode layouts, and talents to new alts.
- **Companion WoW Addon (`v0.4.0`)** — Auto-installed and auto-updated for Retail Midnight (`## Interface: 120107`) to enrich character gold, ilvl, spec, faction, and addon metadata.

---

## Install

1. Go to [**Releases**](https://github.com/Kybertop/WTFVault/releases/latest).
2. Download either:
   - **`WTFVault.exe`** — single standalone executable, run directly from anywhere, **or**
   - **`WTFVault-v0.10.0-windows-x64-portable.zip`** — extract and run `WTFVault.exe`.
3. Requires **Windows 10 / 11 (x64)** with Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11).

All config, rollbacks, and sync state are stored cleanly in `%LOCALAPPDATA%\WTFVault`.

---

## Quick Start

1. **Launch `WTFVault.exe`** — your World of Warcraft installation is detected automatically and the companion addon is installed into `_retail_\Interface\AddOns\WTFVault`.
2. **Connect Cloud** — sign in with **MEGA** (recommended), **Google Drive**, or pick a **Local Folder**.
3. **Choose Main Account & Scope** — pick your main account and sync scope (`WTF + Hybrid AddOns`, `WTF Only`, or `Full Mirror`).
4. **Backup / Restore** — click **Backup Now** on PC #1, then open `WTFVault.exe` on PC #2, sign into the same cloud, and open **Cloud backups** and review the latest version.
5. Choose **Apply profiles on first login** on your main in Overview. With Companion enabled, new characters receive their own copies of supported AceDB profiles as addons load. Log in to your main once to capture its shared Edit Mode layout. Use `/wv status` to see the profile count. You can also set the main in WoW with `/wv setmain`.

The desktop app no longer replaces character files after play. For addons with private per-character settings, use **Copy Settings** before first login with WoW closed. Addon-specific setup prompts may still appear. Existing characters are protected.

---

## Build from Source

Requires **Rust**, **Node.js 20+**, and **Visual Studio Build Tools 2022** (Windows).

```bash
# Run Rust tests
cargo test --workspace

# Build frontend
cd app && npm install && npm run build

# Build standalone Windows executable (embeds UI + companion addon)
cd src-tauri && cargo build --release --features custom-protocol
```

Output binary: `app/src-tauri/target/release/wtfvault-app.exe`

### Play WoW

Choose **Play WoW** in the title bar. Pick a detected client and open 1–8 additional windows. Windowed mode passes `-windowed` to the game and is remembered locally. Choose a preset or enter the width and height in pixels under **Resolution → Custom**. The requested size applies to the game area inside each new window. **Game default** leaves the size unchanged. The launcher uses the game executable directly, so sign in separately and use Battle.net for patches. Review pending cloud changes before starting.

### Mounts and instance records

Mount names, spell icons and English drop sources use [Wago DB2](https://wago.tools/db2/Mount) and the [WoW community listfile](https://github.com/wowdev/wow-listfile). Icons load from Wowhead's CDN. The list still works offline. Super Instance Tracker supplies saved boss and history records. Mount ownership comes from WTFVault Companion, independently of Mounto usage.
