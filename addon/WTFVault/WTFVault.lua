local ADDON_NAME, ns = ...

local ADDON_VERSION = "0.3.0"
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

-- A session stays eligible for load-on-demand addons, but never repeats on /reload.
local session, hooked, applying, loggedIn
local function canonical(key)
    local name, realm = key:match("^(.-) %- (.+)$")
    if not name then return key end
    return name:lower() .. ":" .. realm:gsub("’", ""):gsub("[%s'%-]", ""):lower()
end

local function beginTemplate()
    if session or WTFVaultCharDB.initialized then return end
    local current = ns:GetCurrentProfileKey()
    if not current or current:match("^Unknown %- ") or current:match(" %- Unknown$") or current == "" then return end
    local main = WTFVaultDB.mainCharacterKey
    if type(main) ~= "string" or main == "" or not WTFVaultDB.autoApplyMainTemplate then return end
    local identity = canonical(current)
    if identity == canonical(main) then return end
    for key in pairs(WTFVaultDB.existingProfiles or {}) do
        if type(key) == "string" and canonical(key) == identity then return end
    end
    for _, record in pairs(WTFVaultDB.characters) do
        if type(record) == "table" and type(record.profileKey) == "string"
            and canonical(record.profileKey) == identity then return end
    end
    session = { main = main, target = "WTFVault - " .. current, done = {}, count = 0 }
end

local function applyDatabase(db)
    if session.done[db] or type(db) ~= "table" or type(db.sv) ~= "table" then return end
    local sv = db.sv
    if type(sv.profileKeys) ~= "table" or type(db.SetProfile) ~= "function"
        or type(db.CopyProfile) ~= "function" or type(db.GetCurrentProfile) ~= "function" then return end
    local source = sv.profileKeys[session.main]
    if not source then
        for key, value in pairs(sv.profileKeys) do
            if type(key) == "string" and canonical(key) == canonical(session.main) then
                source = value
                break
            end
        end
    end
    if type(source) ~= "string" or source == "" or source == session.target then return end
    local profiles = sv.profiles
    if type(profiles) ~= "table" or type(rawget(profiles, source)) ~= "table" then return end
    -- Never overwrite a prepared or previously customized copy.
    if rawget(profiles, session.target) then return end
    local previous = db:GetCurrentProfile()
    session.done[db] = true
    local ok = pcall(function()
        db:SetProfile(session.target)
        if db:GetCurrentProfile() ~= session.target then error("Profile unavailable") end
        db:CopyProfile(source)
    end)
    if ok then
        session.count = session.count + 1
        WTFVaultCharDB.templateProfiles = session.count
        WTFVaultCharDB.templateSource = session.main
    else
        pcall(db.SetProfile, db, previous)
        if not rawget(profiles, session.target) then session.done[db] = nil end
    end
end

local function applyLayout()
    if not loggedIn or session.layout or not C_EditMode or not C_EditMode.GetLayouts
        or not C_EditMode.SetActiveLayout then return end
    local name = WTFVaultDB.mainEditModeLayoutName
    if type(name) ~= "string" or name == "" then return end
    local info = C_EditMode.GetLayouts()
    if not info or not info.layouts then return end
    for idx, layout in ipairs(info.layouts) do
        if layout.layoutName == name then
            if info.activeLayout ~= idx + 2 then C_EditMode.SetActiveLayout(idx + 2) end
            session.layout = true
            return
        end
    end
end

local function refreshTemplate()
    if not session or applying or (InCombatLockdown and InCombatLockdown()) then return end
    applying = true
    if LibStub then
        local ok, ace = pcall(LibStub, "AceDB-3.0", true)
        if ok and type(ace) == "table" and type(ace.db_registry) == "table" then
            if hooked ~= ace.New and type(ace.New) == "function" and hooksecurefunc then
                if pcall(hooksecurefunc, ace, "New", refreshTemplate) then hooked = ace.New end
            end
            for db in pairs(ace.db_registry) do
                if not session.done[db] then pcall(applyDatabase, db) end
            end
        end
    end
    pcall(applyLayout)
    applying = false
end

function ns:ApplyMainTemplateOnFirstLogin()
    EnsureTables()
    beginTemplate()
    refreshTemplate()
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

    if ns.GetCurrentProfileKey and WTFVaultDB.mainCharacterKey and canonical(ns:GetCurrentProfileKey()) == canonical(WTFVaultDB.mainCharacterKey) then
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
eventFrame:RegisterEvent("PLAYER_REGEN_ENABLED")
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
        ns:ApplyMainTemplateOnFirstLogin()
        if ns.RegisterSettingsPanel then
            ns:RegisterSettingsPanel()
        end
    elseif event == "ADDON_LOADED" or event == "PLAYER_REGEN_ENABLED" then
        refreshTemplate()
    elseif event == "PLAYER_LOGIN" then
        loggedIn = true
        ns:ApplyMainTemplateOnFirstLogin()
        if not session then WTFVaultCharDB.initialized = true end
        C_Timer.After(0, refreshTemplate)
        EnsureTables()
        ApplyPendingRestoreSyncCVars()
        C_Timer.After(2, function()
            if WTFVaultDB.settings.autoCapture then
                ns:CaptureSnapshot("login")
            end
        end)
    elseif event == "PLAYER_ENTERING_WORLD" then
        refreshTemplate()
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
        refreshTemplate()
        if WTFVaultDB and WTFVaultDB.settings and WTFVaultDB.settings.autoCapture then
            if ns.CollectEditModeExports then
                ns:CollectEditModeExports(time())
            end
            if ns.RefreshUI then
                ns:RefreshUI()
            end
        end
    elseif event == "PLAYER_LOGOUT" then
        if session then WTFVaultCharDB.initialized = true end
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
        session = nil
        WTFVaultDB.autoApplyMainTemplate = true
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
        ns:Print("v" .. ADDON_VERSION .. " | Characters: " .. tostring(countChars) .. " | AddOns: " .. tostring(addonCount) .. " | Main Template: " .. tostring(mainKey) .. " | Profiles copied: " .. tostring(WTFVaultCharDB.templateProfiles or 0))
    else
        if ns.ToggleStatusFrame then
            ns:ToggleStatusFrame()
        else
            ns:Print("Commands: /wv status | /wv sync | /wv setmain")
        end
    end
end
