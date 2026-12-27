## WTFVault 0.6.1 — Windows updater fix

**Already stuck in a loop on an older version?** Quit all WTFVault copies from the system tray, then replace your portable EXE with this release. Keep your existing settings and backups.

- Only one instance runs at a time. Opening another copy brings the existing window forward.
- Updates wait until WoW is closed and no backup or restore is active.
- Require a valid release checksum. Verify the replacement file before restarting, including when the executable has spaces or parentheses in its name.
- A locked executable leaves the current session open. A failed launch restores the previous executable. The updater keeps a local .bak copy after a successful swap.
- A failed automatic attempt never repeats for the same version. Use Update Now for a manual retry.

Download WTFVault.exe or the portable Windows x64 ZIP. SHA256SUMS.txt covers both files.
