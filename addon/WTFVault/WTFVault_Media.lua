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

local hooked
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
    if InCombatLockdown() then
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
    if event ~= "ADDON_LOADED" or (EditModeManagerFrame and not hooked) then refresh() end
end)
SLASH_WTFVAULTMEDIA1 = "/wvmedia"
SlashCmdList.WTFVAULTMEDIA = function()
    if type(WTFVaultDB) ~= "table" then return end
    WTFVaultDB.mediaMarker = not WTFVaultDB.mediaMarker
    refresh()
    print("WTFVault media marker " .. (WTFVaultDB.mediaMarker and "on" or "off"))
end
