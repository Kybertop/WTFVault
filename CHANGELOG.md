## WTFVault 0.4.0

### Moving between PCs

- Back up your main PC first. On another PC, open Cloud backups and restore before launching WoW. You can now browse up to 20 versions even without a local account folder.
- Exit WoW and wait for the upload to finish before switching PCs. Confirmation is enabled by default and stays local to each PC.
- MEGA refreshes the cloud index, verifies the replacement before deleting the previous copy and pauses when it finds duplicate indexes. Uploads recheck the account list before publishing.
- Restores verify the snapshot, save rollback information before changes and stop if WoW is running. Removed forced and queued restores.
- Portable restores remember local graphics differences. Account SavedVariables travel with the backup, including global statistics stored there by add-ons.

### Characters and add-ons

- Fixed a Lua syntax error that prevented the companion status panel from loading.
- Companion 0.2.4 receives the desktop main character selection. New characters can inherit supported AceDB profiles and Edit Mode layouts. Log in to your main and exit WoW to capture the layout.
- Both cleanup paths protect the main character and save a rollback. Cleaned characters are removed from companion statistics. Inactivity alone does not establish deletion.
- Add-on files are optional. Cloud backups list add-on folders with CurseForge search links.
- Updated the first-run guide, motion preferences and Armory 3D retry and fallback handling. Removed Auction House and its Blizzard API login. Name checking is unchanged.

### Limits

Use one PC at a time. Offline edits are not merged. MEGA does not provide an atomic cross-PC lock here. Older files may still consume space after they leave the history list. Restore replaces matching files and leaves unrelated local files intact. Some add-ons show first-login setup before the companion can run.
