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

-- Keep the media command in this existing file for clients with a cached 0.3.0 TOC.
-- Optional visual status for the desktop media overlay. No playback data goes into WoW.
local marker = CreateFrame("Frame", nil, UIParent)
marker:SetFrameStrata("TOOLTIP")
marker:SetPoint("TOPLEFT", UIParent, "TOPLEFT")
marker:Hide()

local squares = {}
for i = 1, 3 do
    squares[i] = marker:CreateTexture(nil, "OVERLAY")
end
squares[1]:SetColorTexture(1, 0, 1)
squares[2]:SetColorTexture(0, 1, 1)

local hooked, combat
local function refresh()
    if not WTFVaultDB or not WTFVaultDB.mediaMarker then
        marker:Hide()
        return
    end
    local _, height = GetPhysicalScreenSize()
    if not height or height <= 0 then return end
    local side = 6 * UIParent:GetHeight() / height
    marker:SetSize(side * 3, side)
    for i, texture in ipairs(squares) do
        texture:SetSize(side, side)
        texture:SetPoint("TOPLEFT", marker, "TOPLEFT", (i-1)*side, 0)
    end
    local edit = EditModeManagerFrame
    if edit and not hooked then
        edit:HookScript("OnShow", refresh)
        edit:HookScript("OnHide", refresh)
        hooked = true
    end
    if combat then
        squares[3]:SetColorTexture(1,0,0)
    elseif edit and edit:IsShown() then
        squares[3]:SetColorTexture(0,1,0)
    else
        squares[3]:SetColorTexture(0,0,1)
    end
    marker:Show()
end

for _, event in ipairs({"PLAYER_ENTERING_WORLD", "PLAYER_REGEN_DISABLED", "PLAYER_REGEN_ENABLED",
                        "DISPLAY_SIZE_CHANGED", "UI_SCALE_CHANGED", "ADDON_LOADED"}) do
    marker:RegisterEvent(event)
end
marker:SetScript("OnEvent", function(_, event)
    if event == "PLAYER_REGEN_DISABLED" then
        combat = true
    elseif event == "PLAYER_REGEN_ENABLED" then
        combat = false
    elseif event == "PLAYER_ENTERING_WORLD" then
        combat = InCombatLockdown()
    end
    if event ~= "ADDON_LOADED" or (EditModeManagerFrame and not hooked) then refresh() end
end)
SLASH_WTFVAULTMEDIA1 = "/wvmedia"
SlashCmdList.WTFVAULTMEDIA = function(message)
    local command = string.lower(message or ""):match("^%s*(.-)%s*$")
    if type(WTFVaultDB) ~= "table" then
        print("WTFVault is loading. Try /wvmedia again after login.")
        return
    end
    if command == "off" then
        WTFVaultDB.mediaMarker = false
    elseif command == "" or command == "on" then
        WTFVaultDB.mediaMarker = true
    elseif command ~= "status" then
        print("Usage: /wvmedia [on|off|status]")
        return
    end
    combat = InCombatLockdown()
    refresh()
    local state = not WTFVaultDB.mediaMarker and "off" or (combat and "on (combat)" or "on")
    print("WTFVault Companion v" .. ns.version .. " | Media marker " .. state .. ". /wvmedia off to disable.")
end
