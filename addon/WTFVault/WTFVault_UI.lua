local _, ns = ...

local statusFrame

local function CountKeys(tbl)
    if type(tbl) ~= "table" then
        return 0
    end
    local n = 0
    for _ in pairs(tbl) do
        n = n + 1
    end
    return n
end

local function CreateDarkPanel(parent, width, height)
    local frame = CreateFrame("Frame", nil, parent, "BackdropTemplate")
    frame:SetSize(width, height)
    frame:SetBackdrop({
        bgFile = "Interface\\Buttons\\WHITE8X8",
        edgeFile = "Interface\\Buttons\\WHITE8X8",
        edgeSize = 1,
    })
    frame:SetBackdropColor(0.067, 0.075, 0.094, 0.96)
    frame:SetBackdropBorderColor(1, 1, 1, 0.08)
    return frame
end

local function CreateFlatButton(parent, label, width, height, onClick)
    local btn = CreateFrame("Button", nil, parent, "BackdropTemplate")
    btn:SetSize(width, height)
    btn:SetBackdrop({
        bgFile = "Interface\\Buttons\\WHITE8X8",
        edgeFile = "Interface\\Buttons\\WHITE8X8",
        edgeSize = 1,
    })
    btn:SetBackdropColor(0.114, 0.129, 0.169, 1)
    btn:SetBackdropBorderColor(0.357, 0.553, 0.937, 0.45)

    local text = btn:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    text:SetPoint("CENTER")
    text:SetText(label)
    text:SetTextColor(0.929, 0.937, 0.961, 1)
    btn.label = text

    btn:SetScript("OnEnter", function(self)
        self:SetBackdropColor(0.165, 0.192, 0.255, 1)
        self:SetBackdropBorderColor(0.357, 0.553, 0.937, 0.85)
    end)
    btn:SetScript("OnLeave", function(self)
        self:SetBackdropColor(0.114, 0.129, 0.169, 1)
        self:SetBackdropBorderColor(0.357, 0.553, 0.937, 0.45)
    end)
    btn:SetScript("OnClick", onClick)
    return btn
end

local function CreateFlatCheckbox(parent, label, initialChecked, onChange)
    local holder = CreateFrame("Button", nil, parent)
    holder:SetSize(440, 22)

    local box = CreateFrame("Frame", nil, holder, "BackdropTemplate")
    box:SetSize(16, 16)
    box:SetPoint("LEFT", 0, 0)
    box:SetBackdrop({
        bgFile = "Interface\\Buttons\\WHITE8X8",
        edgeFile = "Interface\\Buttons\\WHITE8X8",
        edgeSize = 1,
    })

    local fill = box:CreateTexture(nil, "ARTWORK")
    fill:SetPoint("TOPLEFT", 3, -3)
    fill:SetPoint("BOTTOMRIGHT", -3, 3)
    fill:SetColorTexture(0.357, 0.553, 0.937, 1)

    local text = holder:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    text:SetPoint("LEFT", box, "RIGHT", 8, 0)
    text:SetText(label)
    text:SetTextColor(0.929, 0.937, 0.961, 1)

    holder.checked = initialChecked and true or false

    local function UpdateVisual()
        if holder.checked then
            box:SetBackdropColor(0.114, 0.129, 0.169, 1)
            box:SetBackdropBorderColor(0.357, 0.553, 0.937, 0.85)
            fill:Show()
        else
            box:SetBackdropColor(0.086, 0.098, 0.125, 1)
            box:SetBackdropBorderColor(1, 1, 1, 0.16)
            fill:Hide()
        end
    end

    UpdateVisual()
    holder:SetScript("OnClick", function(self)
        self.checked = not self.checked
        UpdateVisual()
        if onChange then
            onChange(self.checked)
        end
    end)

    return holder
end

local function BuildStatusFrame()
    if statusFrame then
        return statusFrame
    end

    local f = CreateDarkPanel(UIParent, 340, 210)
    f:SetPoint("CENTER")
    f:SetMovable(true)
    f:EnableMouse(true)
    f:RegisterForDrag("LeftButton")
    f:SetScript("OnDragStart", f.StartMoving)
    f:SetScript("OnDragStop", f.StopMovingOrSizing)
    f:SetFrameStrata("DIALOG")
    f:Hide()

    local title = f:CreateFontString(nil, "OVERLAY", "GameFontNormal")
    title:SetPoint("TOPLEFT", 16, -14)
    title:SetText("WTFVault Companion")
    title:SetTextColor(0.929, 0.937, 0.961, 1)

    local subtitle = f:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    subtitle:SetPoint("TOPLEFT", title, "BOTTOMLEFT", 0, -4)
    subtitle:SetText("v" .. ns.version .. " | Midnight Retail")
    subtitle:SetTextColor(0.557, 0.584, 0.647, 1)

    local closeBtn = CreateFlatButton(f, "X", 24, 24, function()
        f:Hide()
    end)
    closeBtn:SetPoint("TOPRIGHT", -12, -12)

    local body = f:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    body:SetPoint("TOPLEFT", subtitle, "BOTTOMLEFT", 0, -16)
    body:SetPoint("RIGHT", f, "RIGHT", -16, 0)
    body:SetJustifyH("LEFT")
    body:SetSpacing(5)
    body:SetTextColor(0.84, 0.87, 0.92, 1)
    f.body = body

    local captureBtn = CreateFlatButton(f, "Capture Snapshot Now", 170, 28, function()
        ns:CaptureSnapshot("ui")
        ns:Print("Snapshot captured. Run /reload or log out to write SavedVariables.")
    end)
    captureBtn:SetPoint("BOTTOMLEFT", 16, 16)

    local reloadBtn = CreateFlatButton(f, "Reload UI", 110, 28, function()
        ns:CaptureSnapshot("reload_btn")
        ReloadUI()
    end)
    reloadBtn:SetPoint("BOTTOMRIGHT", -16, 16)

    statusFrame = f
    return f
end

function ns:RefreshUI()
    if not statusFrame or not statusFrame.body then
        return
    end
    local integrity = WTFVaultDB and WTFVaultDB.integrity or {}
    local lastSaved = integrity.lastSavedUtc and date("%Y-%m-%d %H:%M:%S", integrity.lastSavedUtc) or "Never"
    local charCount = CountKeys(WTFVaultDB and WTFVaultDB.characters)
    local addonCount = WTFVaultDB and WTFVaultDB.addons and WTFVaultDB.addons.count or 0
    local editCount = WTFVaultDB and WTFVaultDB.exports and WTFVaultDB.exports.editMode and #(WTFVaultDB.exports.editMode.layouts or {}) or 0
    local talentCount = WTFVaultCharDB and WTFVaultCharDB.exports and WTFVaultCharDB.exports.talents and #(WTFVaultCharDB.exports.talents.loadouts or {}) or 0

    statusFrame.body:SetText(string.format(
        "Last Snapshot: %s\nCharacters Indexed: %d\nInstalled AddOns: %d\nEdit Mode Layouts: %d\nCharacter Talent Loadouts: %d",
        lastSaved,
        charCount,
        addonCount,
        editCount,
        talentCount
    ))
end

function ns:ToggleStatusFrame()
    local f = BuildStatusFrame()
    ns:RefreshUI()
    if f:IsShown() then
        f:Hide()
    else
        f:Show()
    end
end

function ns:RegisterSettingsPanel()
    if not Settings or not Settings.RegisterCanvasLayoutCategory then
        return
    end

    local panel = CreateFrame("Frame")
    panel.name = "WTFVault"

    local header = panel:CreateFontString(nil, "OVERLAY", "GameFontNormalLarge")
    header:SetPoint("TOPLEFT", 16, -16)
    header:SetText("WTFVault Companion Settings")

    local desc = panel:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    desc:SetPoint("TOPLEFT", header, "BOTTOMLEFT", 0, -8)
    desc:SetText("Captures account metadata, addon manifests, Edit Mode layouts, and talent loadouts for WTFVault.")

    local autoCheck = CreateFlatCheckbox(
        panel,
        "Automatically capture snapshot on login, spec change, and logout",
        WTFVaultDB.settings.autoCapture,
        function(val)
            WTFVaultDB.settings.autoCapture = val
        end
    )
    autoCheck:SetPoint("TOPLEFT", desc, "BOTTOMLEFT", 0, -20)

    local quietCheck = CreateFlatCheckbox(
        panel,
        "Suppress WTFVault chat status messages",
        WTFVaultDB.settings.quietChat,
        function(val)
            WTFVaultDB.settings.quietChat = val
        end
    )
    quietCheck:SetPoint("TOPLEFT", autoCheck, "BOTTOMLEFT", 0, -10)

    local captureBtn = CreateFlatButton(panel, "Capture Snapshot Now", 180, 28, function()
        ns:CaptureSnapshot("settings_panel")
        ns:Print("Snapshot captured.")
    end)
    captureBtn:SetPoint("TOPLEFT", quietCheck, "BOTTOMLEFT", 0, -20)

    local category = Settings.RegisterCanvasLayoutCategory(panel, panel.name)
    Settings.RegisterAddOnCategory(category)
end

-- Native controls stay in the original UI file so an existing client can /reload.
local bar = CreateFrame("Frame", "WTFVaultMediaBar", UIParent, "BackdropTemplate")
bar:SetSize(144, 44)
bar:SetFrameStrata("MEDIUM")
bar:SetMovable(true)
bar:SetClampedToScreen(true)
bar:SetBackdrop({bgFile="Interface\\Buttons\\WHITE8X8", edgeFile="Interface\\Buttons\\WHITE8X8", edgeSize=1})
bar:SetBackdropColor(.045,.065,.105,.94)
bar:SetBackdropBorderColor(.36,.54,.79,.8)
bar:Hide()

local function db()
    return type(WTFVaultDB)=="table" and WTFVaultDB or nil
end
local function place()
    local t = db()
    bar:ClearAllPoints()
    bar:SetPoint("CENTER", UIParent, "CENTER", t and tonumber(t.mediaX) or 0, t and tonumber(t.mediaY) or 160)
end
local editing, fighting, hooked, moving = false, false, false, false
local buttons = {}
local function drop()
    if not moving then return end
    moving = false
    bar:StopMovingOrSizing()
    local x,y = bar:GetCenter()
    local cx,cy = UIParent:GetCenter()
    if x and cx and db() then
        WTFVaultDB.mediaX, WTFVaultDB.mediaY = x-cx,y-cy
        place()
    end
end

-- A short equalizer highlight at the release point. No persistent screen indicator.
local flash = CreateFrame("Frame", nil, UIParent)
flash:SetFrameStrata("TOOLTIP")
flash:SetSize(30,8)
flash:EnableMouse(false)
flash:Hide()
local strips = {}
local palette = {{32,112,240},{158,226,255},{0,0,0},{158,226,255},{32,112,240}}
local actionColors = {{168,92,245},{32,227,169},{255,156,56}}
for i,color in ipairs(palette) do
    local tex = flash:CreateTexture(nil,"OVERLAY")
    tex:SetPoint("CENTER",flash,"CENTER",(i-3)*6,0)
    tex:SetSize(6, i==3 and 10 or 6)
    tex:SetColorTexture(color[1]/255,color[2]/255,color[3]/255)
    strips[i] = tex
end
local pulse = 0
local function clicked(index)
    if editing or not bar:IsShown() then return end
    local x,y = GetCursorPosition()
    flash:SetScale(1/UIParent:GetEffectiveScale())
    flash:ClearAllPoints()
    flash:SetPoint("CENTER",UIParent,"BOTTOMLEFT",x,y)
    local color = actionColors[index]
    strips[3]:SetColorTexture(color[1]/255,color[2]/255,color[3]/255)
    flash:Show()
    pulse = pulse + 1
    local tag = pulse
    C_Timer.After(.24,function() if pulse==tag then flash:Hide() end end)
end

local function line(parent,x,w,h)
    local t = parent:CreateTexture(nil,"ARTWORK")
    t:SetPoint("CENTER",parent,"CENTER",x,0)
    t:SetSize(w,h)
    t:SetColorTexture(.91,.95,1)
end
for i=1,3 do
    local b = CreateFrame("Button",nil,bar)
    b:SetSize(42,34)
    b:SetPoint("CENTER",bar,"CENTER",(i-2)*46,0)
    local bg = b:CreateTexture(nil,"BACKGROUND")
    bg:SetAllPoints()
    bg:SetColorTexture(.24,.45,.82,i==2 and .85 or .16)
    local hover = b:CreateTexture(nil,"HIGHLIGHT")
    hover:SetAllPoints()
    hover:SetColorTexture(.68,.85,1,.25)
    local dir = i==1 and -1 or 1
    for j=0,8 do line(b,dir*(j-4)+(i==2 and -4 or 0),1.1,14-j*1.5) end
    if i==2 then line(b,4,2,13); line(b,8,2,13) else line(b,dir*7,2,14) end
    b:SetScript("OnClick",function() clicked(i) end)
    buttons[i] = b
end
local caption = bar:CreateFontString(nil,"OVERLAY","GameFontHighlightSmall")
caption:SetPoint("BOTTOM",bar,"TOP",0,5)
caption:SetText("WTFVault Media  •  Drag")
bar:RegisterForDrag("LeftButton")
bar:SetScript("OnDragStart",function()
    if editing and not fighting then moving=true; bar:StartMoving() end
end)
bar:SetScript("OnDragStop",drop)
local function refresh()
    local t = db()
    editing = not fighting and EditModeManagerFrame and EditModeManagerFrame:IsShown() or false
    if not editing then drop() end
    local shown = t and t.mediaNative and (not fighting or t.mediaCombat==false) or false
    if not shown then flash:Hide() end
    bar:SetShown(shown)
    caption:SetShown(editing)
    bar:EnableMouse(editing)
    for _,b in ipairs(buttons) do b:EnableMouse(not editing) end
    bar:SetBackdropBorderColor(.36,.64,1,editing and 1 or .48)
    if shown then bar:SetAlpha(editing and 1 or (t.mediaHover and 0 or t.mediaOpacity or 1)) end
end
local elapsed = 0
bar:SetScript("OnUpdate",function(_,dt)
    elapsed=elapsed+dt
    if elapsed < .05 or editing then return end
    elapsed=0
    local t = db()
    if t then bar:SetAlpha(bar:IsMouseOver() and 1 or (t.mediaHover and 0 or t.mediaOpacity or 1)) end
end)
local function hookEdit()
    if hooked or not EditModeManagerFrame then return end
    hooked = true
    EditModeManagerFrame:HookScript("OnShow",refresh)
    EditModeManagerFrame:HookScript("OnHide",refresh)
end

local alert = UIParent:CreateFontString(nil,"OVERLAY","GameFontNormalLarge")
alert:SetPoint("CENTER",UIParent,"CENTER",0,105)
alert:SetText("Follow ended")
alert:SetTextColor(1,.5,.18)
alert:Hide()
local events = CreateFrame("Frame")
for _,event in ipairs({"PLAYER_ENTERING_WORLD","PLAYER_REGEN_DISABLED","PLAYER_REGEN_ENABLED","ADDON_LOADED","AUTOFOLLOW_BEGIN","AUTOFOLLOW_END"}) do
    pcall(events.RegisterEvent, events, event)
end
local serial = 0
events:SetScript("OnEvent",function(_,event)
    if event=="ADDON_LOADED" then hookEdit(); return end
    if event=="AUTOFOLLOW_BEGIN" then alert:Hide(); return end
    if event=="AUTOFOLLOW_END" then
        if db() and WTFVaultDB.followAlert ~= false then
            alert:SetText("Follow ended  •  "..UnitName("player"))
            serial=serial+1
            local tag=serial
            alert:Show()
            C_Timer.After(4,function() if tag==serial then alert:Hide() end end)
        end
        return
    end
    if event=="PLAYER_ENTERING_WORLD" then
        fighting=InCombatLockdown()
        if db() then WTFVaultDB.mediaMarker=nil end
        place()
        hookEdit()
    else fighting=event=="PLAYER_REGEN_DISABLED" end
    refresh()
end)
SLASH_WTFVAULTMEDIA1 = "/wvmedia"
SlashCmdList.WTFVAULTMEDIA = function(message)
    local cmd = string.lower(message or ""):match("^%s*(.-)%s*$")
    local t = db()
    if not t then return end
    local opacity = tonumber(cmd:match("^opacity (%d+)$") or "")
    if cmd=="" or cmd=="on" then t.mediaNative=true
    elseif cmd=="off" then t.mediaNative=false
    elseif cmd=="reset" then t.mediaX,t.mediaY=nil,nil; place()
    elseif cmd=="hover" then t.mediaHover=not t.mediaHover
    elseif cmd=="combat" then t.mediaCombat=t.mediaCombat==false
    elseif cmd=="follow" then t.followAlert=t.followAlert==false; alert:Hide()
    elseif opacity then t.mediaOpacity=math.max(.15, math.min(1,opacity/100))
    elseif cmd~="status" then print("/wvmedia on | off | reset | hover | opacity 75 | combat | follow | status"); return end
    refresh()
    local function flag(v) return v and "on" or "off" end
    print("WTFVault "..ns.version.." • Media "..flag(t.mediaNative).." • Hover "..flag(t.mediaHover).." • Hide in combat "..flag(t.mediaCombat~=false).." • Follow alert "..flag(t.followAlert~=false))
end

-- Listen to SilverDragon's public callback. No targeting, scanning or macro execution.
local dragons = {[32491]="Time-Lost Proto-Drake", [32630]="Vyragosa"}
local sightings = CreateFrame("Frame",nil,UIParent)
sightings:SetSize(420,65)
sightings:SetFrameStrata("HIGH")
sightings:SetPoint("TOP",UIParent,"TOP",0,-115)
sightings:EnableMouse(false)
local title = sightings:CreateFontString(nil,"OVERLAY","GameFontNormalLarge")
title:SetPoint("TOP")
local detail = sightings:CreateFontString(nil,"OVERLAY","GameFontHighlight")
detail:SetPoint("TOP",title,"BOTTOM",0,-5)
sightings:Hide()
local connected, last, generation = false, {}, 0
local function seen(_,id,zone,x,y,dead,source)
    if issecretvalue and (issecretvalue(id) or issecretvalue(source) or issecretvalue(dead)
        or issecretvalue(x) or issecretvalue(y)) then return end
    local t = db()
    if not t or dead or source=="fake" then return end
    local test = source=="preview"
    if not test and (t.rareMode=="off" or (not dragons[id] and t.rareMode~="all")) then return end
    local channel, sender = string.match(source or "", "^sync:([^:]+):(.+)$")
    if channel and channel~="PARTY" and channel~="RAID" then return end
    local who = sender or (UnitName("player").." - "..GetRealmName())
    local now = GetTime()
    local key = tostring(id)..who
    if not test then
        if last[key] and now-last[key]<20 then return end
        last[key]=now
    end
    local name = dragons[id] or (SilverDragon and SilverDragon:NameForMob(id)) or "Rare"
    local coords = ""
    if type(x)=="number" and type(y)=="number" and x>0 and y>0 and x<=1 and y<=1 then
        coords = string.format("  •  %.1f, %.1f",100*x,100*y)
    end
    local label = (test and "Preview  •  " or (sender and "Group report  •  " or "Spotted by  •  "))..who..coords
    generation=generation+1
    local current = generation
    title:SetText(name)
    detail:SetText(label)
    sightings:Show()
    print("|cffffc45c"..name.."|r  "..label)
    if not sender and not test and FlashClientIcon then pcall(FlashClientIcon,true) end
    C_Timer.After(16,function() if current==generation then sightings:Hide() end end)
end
local function connect()
    if not connected and SilverDragon and SilverDragon.RegisterCallback then
        SilverDragon.RegisterCallback(sightings,"Seen",seen)
        connected=true
    end
end
sightings:RegisterEvent("ADDON_LOADED")
sightings:RegisterEvent("PLAYER_LOGIN")
sightings:SetScript("OnEvent",connect)
connect()
SLASH_WTFVAULTRARE1="/wvrare"
SlashCmdList.WTFVAULTRARE=function(message)
    local mode=string.lower(message or ""):match("^%s*(.-)%s*$")
    if not db() then return end
    connect()
    if mode=="test" then
        seen(nil,32491,nil,0,0,false,"preview")
    elseif mode=="off" or mode=="dragons" or mode=="all" then
        WTFVaultDB.rareMode=mode
    end
    print("WTFVault • SilverDragon "..(connected and "connected" or "missing").." • "..(WTFVaultDB.rareMode or "dragons").." • /wvrare dragons | all | test | off")
end
