# WTFVault 0.9.2 · Companion 0.3.2

- Companion can install and update while WoW is running. Open WTFVault or click Refresh with Companion auto-updates enabled. The media settings also offer a manual Retail repair.
- After combat, type **/reload** in each open client. The media command now loads from a UI file already known to Companion 0.3.0. If WoW has never loaded the addon, check the AddOns list and restart that client if necessary.
- Enable **Hide in combat** in the desktop media settings. Type **/wvmedia** in game to enable the marker. Repeating the command keeps it on. Use **/wvmedia status** to check the loaded version and **/wvmedia off** to disable it.
- Combat events now set the marker state directly. The desktop widget still needs a visible marker in the upper left of the foreground client.
- Updates write bundled Companion files only, with the manifest last. Game settings, restores and account transfers retain their existing protections.
