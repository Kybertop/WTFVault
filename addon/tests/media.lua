local function noop() end
local textures, cb, combat = {}, nil, false
local frame = {
    SetFrameStrata=noop, SetPoint=noop, SetSize=noop, RegisterEvent=noop,
    Hide=function(self) self.visible=false end,
    Show=function(self) self.visible=true end,
    SetScript=function(_,_,handler) cb=handler end,
    CreateTexture=function()
        local texture = {SetSize=noop,SetPoint=noop,SetColorTexture=function(self,r,g,b)
            self.color = r*4+g*2+b
        end}
        table.insert(textures,texture)
        return texture
    end
}
UIParent = { GetHeight=function() return 720 end }
function GetPhysicalScreenSize() return 1920,1080 end
function CreateFrame() return frame end
function InCombatLockdown() return combat end
WTFVaultDB, SlashCmdList = {}, {}
assert(loadfile("addon/WTFVault/WTFVault_UI.lua"))("WTFVault", {version="0.3.2"})
cb(frame,"PLAYER_ENTERING_WORLD")
assert(not frame.visible)
SlashCmdList.WTFVAULTMEDIA()
assert(frame.visible and textures[1].color==5 and textures[2].color==3 and textures[3].color==1)
EditModeManagerFrame = {
    IsShown=function() return true end,
    HookScript=function(self,event,handler) self[event]=handler end
}
cb(frame,"ADDON_LOADED")
EditModeManagerFrame.OnShow()
assert(textures[3].color==2)
combat=true
cb(frame,"PLAYER_REGEN_DISABLED")
assert(textures[3].color==4)
combat=false
cb(frame,"PLAYER_REGEN_ENABLED")
assert(textures[3].color==2)
SlashCmdList.WTFVAULTMEDIA()
SlashCmdList.WTFVAULTMEDIA("status")
assert(frame.visible)
SlashCmdList.WTFVAULTMEDIA("off")
assert(not frame.visible)
