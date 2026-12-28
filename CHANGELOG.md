# WTFVault 0.8.0

## Transfer selected AddOns between accounts

1. Open the source account in **Account Overview** and choose **Transfer AddOns**. This appears when another local account exists in the same game version.
2. Select the destination. Choose both characters for character settings. Configured mains are preselected when available.
3. Search for AddOns and change **Skip** only for the files you want.
4. Choose **Review transfer**. Check the destination and file actions before copying. Use **Rollback History** to undo.

| Option | What changes |
| --- | --- |
| Profile only | Creates a separate copy of a supported AceDB profile and its saved module profiles. Assigns it to the destination character. Unsupported profiles stop the review. |
| Character file | Copies the selected per-character SavedVariables file into the chosen character folder. |
| Full account file | Copies the whole selected AddOn file. This can overwrite other characters’ profiles, history and statistics in that file. Requires confirmation. |

This is a one-time local copy. Source files, account names, main character assignments and unselected files stay intact. Normal cloud sync settings still apply. The transfer excludes WTFVault.lua. Select up to 128 MB of source and destination data per batch.

## While WoW is running

- Review and approve a transfer with **Queue after exit**. Keep the dialog open until all WoW clients exit. Cancel anytime while waiting.
- If selected files change before copying, review again. WoW can rewrite SavedVariables on logout or /reload.
- Draft advanced edits in **Settings Tree Browser** while playing. Saving requires all clients to close.
