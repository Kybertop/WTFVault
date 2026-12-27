-- Run from the repo root with Lua. Optionally supply a local AceDB-3.0.lua path.
local main, current = "Hero - Test Realm", "Alt - Another Realm"
local target = "WTFVault - " .. current
local event, combat, layout
local function noop() end
SlashCmdList = {}
C_Timer = { After = noop } -- No timers run in these tests.
function CreateFrame()
    return { RegisterEvent = noop, SetScript = function(_, _, handler) event = handler end }
end
function InCombatLockdown() return combat end
function GetBuildInfo() return "12", "1", nil, 120107 end
function time() return 1 end
function UnitFactionGroup() return "Alliance" end
function UnitClass() return "Mage", "MAGE" end
function UnitRace() return "Human", "Human" end
function GetLocale() return "enUS" end
function GetCurrentRegionName() return "EU" end
function GetCurrentRegion() return 3 end
function GetRealmName() return "Another Realm" end
function UnitNameUnmodified() return "Alt" end
strlenutf8 = string.len
function hooksecurefunc(obj, method, cb)
    local f = obj[method]
    obj[method] = function(...)
        local result = f(...)
        cb(...)
        return result
    end
end
C_EditMode = {
    GetLayouts = function() return {activeLayout=layout, layouts={{layoutName="Main UI"}}} end,
    SetActiveLayout = function(n) layout = n end
}
local ace = {}
LibStub = setmetatable({NewLibrary=function() return ace end, GetLibrary=noop}, {
    __call=function() return ace end
})
if arg[1] then
    assert(loadfile(arg[1]))()
else
    function ace:New(sv)
        local db = {sv=sv}
        function db:GetCurrentProfile() return sv.profileKeys[current] end
        function db:SetProfile(key) sv.profileKeys[current] = key end
        function db:CopyProfile(src) sv.profiles[self:GetCurrentProfile()] = {scale=sv.profiles[src].scale} end
        self.db_registry[db] = true
        return db
    end
end

local function database()
    return ace:New({profileKeys={[main]="Main", [current]="Default"},
        profiles={Main={scale=2}, Default={scale=1}}})
end
local function login(enabled, existing, initialized)
    ace.db_registry = {}
    local db = database()
    WTFVaultDB = { mainCharacterKey=main, mainEditModeLayoutName="Main UI" }
    WTFVaultCharDB = { initialized=initialized }
    WTFVaultPendingMain = {key=main, enabled=enabled, existing=existing or {}}
    local ns = { GetCurrentProfileKey=function() return current end }
    assert(loadfile("addon/WTFVault/WTFVault.lua"))("WTFVault", ns)
    event(nil, "ADDON_LOADED", "WTFVault")
    event(nil, "PLAYER_LOGIN")
    return db
end
assert(login(false):GetCurrentProfile()=="Default")
assert(login(true, {["Alt - AnotherRealm"]=true}):GetCurrentProfile()=="Default")
assert(login(true, {}, true):GetCurrentProfile()=="Default")
local first = login(true)
assert(first:GetCurrentProfile()==target and first.sv.profiles[target].scale==2)
assert(layout==3)
first.sv.profiles[target].scale=9
event(nil, "PLAYER_ENTERING_WORLD")
assert(first.sv.profiles.Main.scale==2 and first.sv.profiles[target].scale==9)
local late = database()
assert(late:GetCurrentProfile()==target)
combat=true
local delayed = database()
assert(delayed:GetCurrentProfile()=="Default")
combat=false
event(nil,"PLAYER_REGEN_ENABLED")
assert(delayed:GetCurrentProfile()==target)
event(nil,"PLAYER_LOGOUT")
assert(WTFVaultCharDB.initialized and WTFVaultCharDB.templateProfiles==3)
print("PASS: login, ownership, existing alts, late databases, combat, layout, logout")
