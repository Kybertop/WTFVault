local ADDON_NAME, ns = ...

local ADDON_VERSION = "0.1.0"
local SCHEMA_VERSION = 1

local SYNC_CVARS = {
    "synchronizeConfig",
    "synchronizeBindings",
    "synchronizeMacros",
    "synchronizeChatFrames",
}

ns.addonName = ADDON_NAME
ns.version = ADDON_VERSION
ns.schemaVersion = SCHEMA_VERSION

local function EnsureTables()
    if type(WTFVaultDB) ~= "table" then
        WTFVaultDB = {}
    end
    if type(WTFVaultDB.integrity) ~= "table" then
        WTFVaultDB.integrity = {}
    end
    if type(WTFVaultDB.characters) ~= "table" then
        WTFVaultDB.characters = {}
    end
    if type(WTFVaultDB.addons) ~= "table" then
        WTFVaultDB.addons = {}
    end
    if type(WTFVaultDB.exports) ~= "table" then
        WTFVaultDB.exports = {}
    end
    if type(WTFVaultDB.settings) ~= "table" then
        WTFVaultDB.settings = {
            autoCapture = true,
            quietChat = false,
        }
    end

    if type(WTFVaultCharDB) ~= "table" then
        WTFVaultCharDB = {}
    end
    if type(WTFVaultCharDB.exports) ~= "table" then
        WTFVaultCharDB.exports = {}
    end
end

function ns:Print(msg)
    if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.quietChat then
        return
    end
    DEFAULT_CHAT_FRAME:AddMessage("|cff5b8def[WTFVault]|r " .. tostring(msg))
end

local function ApplyPendingRestoreSyncCVars()
    if not WTFVaultDB or not WTFVaultDB.restorePendingSyncCVars then
        return
    end

    local targets = WTFVaultDB.restorePendingSyncCVars
    if type(targets) == "table" then
        for _, cvarName in ipairs(SYNC_CVARS) do
            if targets[cvarName] ~= nil then
                pcall(C_CVar.SetCVar, cvarName, tostring(targets[cvarName]))
            end
        end
    else
        for _, cvarName in ipairs(SYNC_CVARS) do
            pcall(C_CVar.SetCVar, cvarName, "1")
        end
    end

    WTFVaultDB.restorePendingSyncCVars = nil
    WTFVaultDB.lastRestoreHandoffUtc = time()
    ns:Print("Restored local settings loaded. Blizzard server-sync CVars re-enabled.")
end

function ns:CaptureSnapshot(reason)
    EnsureTables()

    local versionStr, buildStr, _, interfaceVersion = GetBuildInfo()
    local nowUtc = time()

    WTFVaultDB.integrity = {
        schemaVersion = SCHEMA_VERSION,
        populated = true,
        addonVersion = ADDON_VERSION,
        lastSavedUtc = nowUtc,
        clientVersion = versionStr or "",
        clientBuild = buildStr or "",
        interfaceVersion = interfaceVersion or 0,
        lastCaptureReason = reason or "manual",
    }

    if ns.CollectCharacterMetadata then
        ns:CollectCharacterMetadata(nowUtc)
    end
    if ns.CollectInstalledAddOns then
        ns:CollectInstalledAddOns(nowUtc)
    end
    if ns.CollectEditModeExports then
        ns:CollectEditModeExports(nowUtc)
    end
    if ns.CollectTalentExports then
        ns:CollectTalentExports(nowUtc)
    end
    if ns.CollectActiveProfiles then
        ns:CollectActiveProfiles(nowUtc)
    end

    if ns.RefreshUI then
        ns:RefreshUI()
    end
end

local eventFrame = CreateFrame("Frame")
eventFrame:RegisterEvent("ADDON_LOADED")
eventFrame:RegisterEvent("PLAYER_LOGIN")
eventFrame:RegisterEvent("PLAYER_ENTERING_WORLD")
eventFrame:RegisterEvent("PLAYER_LOGOUT")
eventFrame:RegisterEvent("TRAIT_CONFIG_LIST_UPDATED")
eventFrame:RegisterEvent("ACTIVE_PLAYER_SPECIALIZATION_CHANGED")
eventFrame:RegisterEvent("EDIT_MODE_LAYOUTS_UPDATED")

eventFrame:SetScript("OnEvent", function(_, event, arg1)
    if event == "ADDON_LOADED" and arg1 == ADDON_NAME then
        EnsureTables()
        if ns.RegisterSettingsPanel then
            ns:RegisterSettingsPanel()
        end
    elseif event == "PLAYER_LOGIN" then
        EnsureTables()
        ApplyPendingRestoreSyncCVars()
        C_Timer.After(2, function()
            if WTFVaultDB.settings.autoCapture then
                ns:CaptureSnapshot("login")
            end
        end)
    elseif event == "PLAYER_ENTERING_WORLD" then
        if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.autoCapture then
            C_Timer.After(3, function()
                ns:CaptureSnapshot("world")
            end)
        end
    elseif event == "TRAIT_CONFIG_LIST_UPDATED" or event == "ACTIVE_PLAYER_SPECIALIZATION_CHANGED" then
        if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.autoCapture then
            if ns.CollectCharacterMetadata then
                ns:CollectCharacterMetadata(time())
            end
            if ns.CollectTalentExports then
                ns:CollectTalentExports(time())
            end
            if ns.RefreshUI then
                ns:RefreshUI()
            end
        end
    elseif event == "EDIT_MODE_LAYOUTS_UPDATED" then
        if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.autoCapture then
            if ns.CollectEditModeExports then
                ns:CollectEditModeExports(time())
            end
            if ns.RefreshUI then
                ns:RefreshUI()
            end
        end
    elseif event == "PLAYER_LOGOUT" then
        ns:CaptureSnapshot("logout")
    end
end)

SLASH_WTFVAULT1 = "/wtfvault"
SLASH_WTFVAULT2 = "/wv"
SlashCmdList["WTFVAULT"] = function(input)
    local cmd = strtrim(string.lower(input or ""))
    if cmd == "sync" or cmd == "capture" then
        ns:CaptureSnapshot("slash")
        ns:Print("Snapshot captured. Type /reload or log out to flush SavedVariables to disk.")
    elseif cmd == "status" then
        EnsureTables()
        local countChars = 0
        for _ in pairs(WTFVaultDB.characters) do
            countChars = countChars + 1
        end
        local countAddons = WTFVaultDB.addons and WTFVaultDB.addons.count or 0
        ns:Print(string.format("Version %s | Characters: %d | AddOns: %d", ADDON_VERSION, countChars, countAddons))
    else
        if ns.ToggleStatusFrame then
            ns:ToggleStatusFrame()
        end
    end
end
