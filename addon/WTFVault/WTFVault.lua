local ADDON_NAME, ns = ...

local ADDON_VERSION = "0.2.5"
local SCHEMA_VERSION = 2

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
    if type(WTFVaultDB.accountCollections) ~= "table" then
        WTFVaultDB.accountCollections = {}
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
    if WTFVaultDB.autoApplyMainTemplate == nil then
        WTFVaultDB.autoApplyMainTemplate = true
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

local function GetActiveEditModeLayoutName()
    if not C_EditMode or not C_EditMode.GetLayouts then
        return nil
    end
    local ok, info = pcall(C_EditMode.GetLayouts)
    if not ok or type(info) ~= "table" or type(info.layouts) ~= "table" then
        return nil
    end
    local activeIdx = info.activeLayout
    if activeIdx and activeIdx > 2 then
        local layout = info.layouts[activeIdx - 2]
        if type(layout) == "table" and layout.layoutName then
            return layout.layoutName
        end
    end
    return nil
end

function ns:ApplyMainTemplateOnFirstLogin()
    EnsureTables()
    if WTFVaultCharDB.initialized then
        return
    end

    local currentKey = ns.GetCurrentProfileKey and ns:GetCurrentProfileKey() or ""
    local mainKey = WTFVaultDB.mainCharacterKey
    if type(WTFVaultDB.existingProfiles) == "table" and WTFVaultDB.existingProfiles[currentKey] then
        WTFVaultCharDB.initialized = true
        return
    end
    if type(mainKey) == "string" and mainKey ~= "" and mainKey ~= currentKey and WTFVaultDB.autoApplyMainTemplate ~= false then
        local appliedCount = 0

        -- 1. Live in-game AceDB-3.0 profile sync
        if LibStub then
            local AceDB = LibStub("AceDB-3.0", true)
            if AceDB and type(AceDB.db_registry) == "table" then
                for db in pairs(AceDB.db_registry) do
                    if type(db) == "table" and type(db.sv) == "table" and type(db.sv.profileKeys) == "table" then
                        local targetProfile = db.sv.profileKeys[mainKey]
                        local copyName = "WTFVault - " .. currentKey
                        local profiles = db.sv.profiles
                        if currentKey ~= "" and type(targetProfile) == "string" and targetProfile ~= copyName
                            and type(profiles) == "table" and type(profiles[targetProfile]) == "table"
                            and not profiles[copyName] and type(db.SetProfile) == "function"
                            and type(db.CopyProfile) == "function" and type(db.GetCurrentProfile) == "function" then
                            local previous = db:GetCurrentProfile()
                            local ok = pcall(function()
                                db:SetProfile(copyName)
                                if db:GetCurrentProfile() ~= copyName then error("Profile unavailable") end
                                db:CopyProfile(targetProfile)
                            end)
                            if ok then
                                appliedCount = appliedCount + 1
                            else
                                pcall(db.SetProfile, db, previous)
                            end
                        end
                    end
                end
            end
        end

        -- 2. Live in-game Edit Mode layout sync
        local layoutName = WTFVaultDB.mainEditModeLayoutName
        if type(layoutName) == "string" and layoutName ~= "" and C_EditMode and C_EditMode.GetLayouts and C_EditMode.SetActiveLayout then
            local ok, info = pcall(C_EditMode.GetLayouts)
            if ok and type(info) == "table" and type(info.layouts) == "table" then
                for idx, layout in ipairs(info.layouts) do
                    if type(layout) == "table" and layout.layoutName == layoutName then
                        pcall(C_EditMode.SetActiveLayout, idx + 2)
                        break
                    end
                end
            end
        end

        ns:Print("Applied main character template profiles from " .. mainKey .. " (" .. tostring(appliedCount) .. " addons).")
    end

    WTFVaultCharDB.initialized = true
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

    if ns.GetCurrentProfileKey and ns:GetCurrentProfileKey() == WTFVaultDB.mainCharacterKey then
        WTFVaultDB.mainEditModeLayoutName = GetActiveEditModeLayoutName()
    end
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

local pendingMetaRefresh = false
local function QueueLightMetadataRefresh()
    if pendingMetaRefresh then
        return
    end
    pendingMetaRefresh = true
    C_Timer.After(1, function()
        pendingMetaRefresh = false
        if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.autoCapture and ns.CollectCharacterMetadata then
            ns:CollectCharacterMetadata(time())
        end
    end)
end

local eventFrame = CreateFrame("Frame")
eventFrame:RegisterEvent("ADDON_LOADED")
eventFrame:RegisterEvent("PLAYER_LOGIN")
eventFrame:RegisterEvent("PLAYER_ENTERING_WORLD")
eventFrame:RegisterEvent("PLAYER_LOGOUT")
eventFrame:RegisterEvent("PLAYER_MONEY")
eventFrame:RegisterEvent("PLAYER_EQUIPMENT_CHANGED")
eventFrame:RegisterEvent("PLAYER_LEVEL_UP")
eventFrame:RegisterEvent("PLAYER_AVG_ITEM_LEVEL_UPDATE")
eventFrame:RegisterEvent("ZONE_CHANGED_NEW_AREA")
eventFrame:RegisterEvent("TRAIT_CONFIG_LIST_UPDATED")
eventFrame:RegisterEvent("ACTIVE_PLAYER_SPECIALIZATION_CHANGED")
eventFrame:RegisterEvent("EDIT_MODE_LAYOUTS_UPDATED")

eventFrame:SetScript("OnEvent", function(_, event, arg1)
    if event == "ADDON_LOADED" and arg1 == ADDON_NAME then
        EnsureTables()
        -- Desktop submits a one-time choice, scoped to this WoW account.
        if type(WTFVaultPendingMain) == "table" then
            local choice = WTFVaultPendingMain
            if WTFVaultDB.mainCharacterKey ~= choice.key then
                WTFVaultDB.mainEditModeLayoutName = nil
            end
            WTFVaultDB.mainCharacterKey = choice.key
            WTFVaultDB.autoApplyMainTemplate = choice.enabled == true
            WTFVaultDB.existingProfiles = choice.existing
            WTFVaultPendingMain = nil
        end
        if ns.RegisterSettingsPanel then
            ns:RegisterSettingsPanel()
        end
    elseif event == "PLAYER_LOGIN" then
        EnsureTables()
        ApplyPendingRestoreSyncCVars()
        C_Timer.After(2, function()
            ns:ApplyMainTemplateOnFirstLogin()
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
    elseif event == "PLAYER_MONEY" or event == "PLAYER_EQUIPMENT_CHANGED" or event == "PLAYER_LEVEL_UP" or event == "PLAYER_AVG_ITEM_LEVEL_UPDATE" or event == "ZONE_CHANGED_NEW_AREA" then
        QueueLightMetadataRefresh()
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
    elseif cmd == "setmain" then
        EnsureTables()
        local key = ns:GetCurrentProfileKey()
        WTFVaultDB.mainCharacterKey = key
        WTFVaultDB.mainEditModeLayoutName = GetActiveEditModeLayoutName()
        WTFVaultCharDB.initialized = true
        ns:CaptureSnapshot("setmain")
        ns:Print("Main template character set to " .. key .. ". New characters will auto-apply its profiles.")
    elseif cmd == "status" then
        EnsureTables()
        local countChars = 0
        for _ in pairs(WTFVaultDB.characters) do
            countChars = countChars + 1
        end
        local addonCount = (WTFVaultDB.addons and WTFVaultDB.addons.count) or 0
        local mainKey = WTFVaultDB.mainCharacterKey or "none"
        ns:Print("v" .. ADDON_VERSION .. " | Characters: " .. tostring(countChars) .. " | AddOns: " .. tostring(addonCount) .. " | Main Template: " .. tostring(mainKey))
    else
        if ns.ToggleStatusFrame then
            ns:ToggleStatusFrame()
        else
            ns:Print("Commands: /wv status | /wv sync | /wv setmain")
        end
    end
end
