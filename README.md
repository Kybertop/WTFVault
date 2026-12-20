# WTFVault

Cloud-synced World of Warcraft settings manager and companion addon built with **Rust**, **Tauri v2**, **Svelte 5**, and **Tailwind CSS v4**.

## Project Layout

- \`addon/WTFVault/\` — Retail **Midnight 12.1.7** (\`## Interface: 120107\`) companion addon. Captures account integrity header (\`populated = true\`), character metadata (class, level, spec, realm), installed addon manifest (\`C_AddOns\`), Edit Mode layouts (\`C_EditMode\`), Talent loadouts (\`C_ClassTalents\` / \`C_Traits\`), active profiles (AceDB-3.0, ElvUI, Details, Plater, BigWigs, DBM, Cell), and handles the Blizzard server-sync CVar restore handoff.
- \`crates/wtfvault-core/\` — Pure Rust sync engine (zero GUI deps):
  - \`wow/\`: Multi-flavor WoW discovery, \`Config.wtf\` hardware vs portable CVar splitter, \`.toc\` scanner (Hybrid vs Full Mirror AddOns), exclusion of \`*.lua.bak\` and \`cache.md5\`.
  - \`lua_parser/\`: Safe \`winnow\` Lua SavedVariables AST parser (never executes Lua), profile detector, and surgical \`clear_addon_settings\` with automatic pre-clear rollback.
  - \`storage/\`: Content-addressed SHA-256 + Zstd snapshot engine, lightweight \`index.json\`, crash-safe atomic writes, and optional client-side E2EE (\`Argon2id\` + \`XChaCha20-Poly1305\`).
  - \`safety/\`: All 5 safety guards — Empty Account Guard, WoW Process Lock Guard, Atomic Restore + 1-Click Rollback + Blizzard Server-Sync Handoff, 3-Way Conflict Detection, and Rollback Retention.
  - \`cloud/\`: Pluggable async \`CloudProvider\` trait with \`GoogleDriveProvider\` (OAuth 2.0 PKCE loopback + Windows Credential Manager via \`keyring\`) and \`LocalDirProvider\` for offline/E2E testing.
- \`app/\` — Tauri v2 desktop application + Svelte 5 dark-mode UI:
  - Destroys WebView2 when closed to System Tray (leaving only the pure-Rust daemon running at ~8-15 MB RAM).
  - Debounced \`notify\` watcher, \`Wow.exe\` exit watcher with queued restore support, custom frameless bottom-right pop-out alert window (\`/popout\`).

## Installing the Companion Addon

Copy \`addon/WTFVault\` into:
\`\`\`
C:\Program Files (x86)\World of Warcraft\_retail_\Interface\AddOns\WTFVault
\`\`\`
Use \`/wtfvault\` or \`/wv\` in-game to open the status window, or \`/wv sync\` to capture a snapshot immediately.

## Running & Building on Windows

### Prerequisites
- Rust toolchain (\`rustup\`) + MSVC Build Tools (Visual Studio Build Tools with C++ workload)
- Node.js 20+ and npm
- Tauri CLI: \`cargo install tauri-cli --version "^2"\`

### 1. Run Core Automated Tests
\`\`\`powershell
cargo test --workspace
\`\`\`

### 2. Run Desktop App in Dev Mode
\`\`\`powershell
cd app
npm install
cargo tauri dev
\`\`\`

### 3. Build Windows Installer (.msi / .exe)
\`\`\`powershell
cd app
npm install
cargo tauri build
\`\`\`

## Setting Up Google Drive OAuth (Personal Free Setup)

1. Open [Google Cloud Console](https://console.cloud.google.com/) and create a project (e.g. \`WTFVault\`).
2. Enable the **Google Drive API**.
3. Go to **APIs & Services -> OAuth consent screen**, choose **External** (Testing mode) and add your own Google account as a Test User.
4. Go to **Credentials -> Create Credentials -> OAuth client ID**, choose **Desktop app**.
5. Paste the generated **Client ID** (and optional Client Secret) into **WTFVault -> Cloud & Security -> Google Drive** and click **Sign in with Google**.
