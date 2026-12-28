local noop=function() end
local buttons,frames,texts,timers,flashes = {},{},{},{},0
local function frame()
    local f={scripts={},visible=true}
    function f:Hide() self.visible=false end
    function f:Show() self.visible=true end
    function f:IsShown() return self.visible end
    function f:SetShown(state) self.visible=state end
    function f:SetScript(name,callback) self.scripts[name]=callback end
    function f:HookScript(name,callback) self.scripts[name]=callback end
    function f:CreateTexture() return frame() end
    function f:CreateFontString() local t=frame(); texts[#texts+1]=t; return t end
    function f:SetText(s) self.text=s end
    function f:EnableMouse(enabled) self.mouse=enabled end
    function f:RegisterEvent(event) self.scripts[event]=true end
    return setmetatable(f,{__index=function() return noop end})
end
function CreateFrame(kind,name)
    local f=frame()
    frames[#frames+1]=f
    if name then _G[name]=f end
    if kind=="Button" then buttons[#buttons+1]=f end
    return f
end
UIParent,EditModeManagerFrame=frame(),frame()
function UIParent:GetEffectiveScale() return 1 end
EditModeManagerFrame:Hide()
WTFVaultDB,SlashCmdList,C_Timer={mediaMarker=true},{},{After=function(_,cb) timers[#timers+1]=cb end}
function InCombatLockdown() return false end
function GetTime() return 42 end
function GetRealmName() return "Realm" end
function UnitName() return "Hunter" end
function FlashClientIcon() flashes=flashes+1 end
function GetCursorPosition() return 55,66 end
local seen
SilverDragon={RegisterCallback=function(_,event,cb) assert(event=="Seen");seen=cb end}
assert(loadfile("addon/WTFVault/WTFVault_UI.lua"))("WTFVault",{version="0.4.0"})
local function event(key)
    for _,f in ipairs(frames) do if f.scripts[key] then f.scripts.OnEvent(f,key) end end
end
event("PLAYER_ENTERING_WORLD")
local bar=WTFVaultMediaBar
assert(not bar.visible and not WTFVaultDB.mediaMarker)
SlashCmdList.WTFVAULTMEDIA("on")
assert(bar.visible and buttons[2].mouse)
buttons[2].scripts.OnClick()
assert(frames[2].visible)
timers[1]()
assert(not frames[2].visible)
EditModeManagerFrame:Show()
EditModeManagerFrame.scripts.OnShow()
assert(bar.mouse and not buttons[2].mouse)
event("PLAYER_REGEN_DISABLED")
assert(not bar.visible)
EditModeManagerFrame:Hide()
event("PLAYER_REGEN_ENABLED")
assert(bar.visible and not bar.mouse)
event("AUTOFOLLOW_END")
assert(texts[2].visible)
event("AUTOFOLLOW_BEGIN")
assert(not texts[2].visible)
seen(nil,32491,120,.32,.5,false,"target")
assert(flashes==1 and texts[4].text:match("Hunter"))
seen(nil,32491,120,.32,.5,false,"target")
seen(nil,32630,120,.32,.5,true,"target")
seen(nil,32630,120,.32,.5,false,"fake")
seen(nil,111,120,.32,.5,false,"target")
assert(flashes==1)
seen(nil,32630,120,.32,.5,false,"sync:PARTY:Alt")
assert(texts[4].text:match("Alt") and flashes==1)
SlashCmdList.WTFVAULTRARE("off")
seen(nil,32630,120,.32,.5,false,"target")
assert(flashes==1)
SlashCmdList.WTFVAULTMEDIA("off")
assert(not bar.visible)
print("PASS: native media, Edit Mode, combat, follow and rare alerts")
