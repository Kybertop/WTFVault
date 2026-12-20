local _, ns = ...

function ns:CollectEditModeExports(nowUtc)
    if not C_EditMode or not C_EditMode.GetLayouts or not C_EditMode.ConvertLayoutInfoToString then
        return
    end

    local ok, layoutsInfo = pcall(C_EditMode.GetLayouts)
    if not ok or type(layoutsInfo) ~= "table" or type(layoutsInfo.layouts) ~= "table" then
        return
    end

    local exported = {}
    for index, layoutInfo in ipairs(layoutsInfo.layouts) do
        local convOk, exportString = pcall(C_EditMode.ConvertLayoutInfoToString, layoutInfo)
        if convOk and type(exportString) == "string" and exportString ~= "" then
            exported[#exported + 1] = {
                index = index,
                name = layoutInfo.layoutName or ("Layout " .. tostring(index)),
                layoutType = layoutInfo.layoutType or 0,
                exportString = exportString,
            }
        end
    end

    WTFVaultDB.exports.editMode = {
        capturedUtc = nowUtc,
        activeLayout = layoutsInfo.activeLayout or 0,
        layouts = exported,
    }
end

function ns:CollectTalentExports(nowUtc)
    if not C_ClassTalents or not C_Traits or not C_Traits.GenerateImportString then
        return
    end

    local specIndex = C_SpecializationInfo and C_SpecializationInfo.GetSpecialization and C_SpecializationInfo.GetSpecialization() or GetSpecialization()
    if not specIndex then
        return
    end

    local specId
    if C_SpecializationInfo and C_SpecializationInfo.GetSpecializationInfo then
        specId = C_SpecializationInfo.GetSpecializationInfo(specIndex)
    else
        specId = GetSpecializationInfo(specIndex)
    end
    if not specId then
        return
    end

    local okIds, configIds = pcall(C_ClassTalents.GetConfigIDsBySpecID, specId)
    if not okIds or type(configIds) ~= "table" then
        return
    end

    local activeConfigId = nil
    local okActive, activeId = pcall(C_ClassTalents.GetActiveConfigID)
    if okActive then
        activeConfigId = activeId
    end

    local loadouts = {}
    for _, configId in ipairs(configIds) do
        local infoOk, configInfo = pcall(C_Traits.GetConfigInfo, configId)
        local strOk, importStr = pcall(C_Traits.GenerateImportString, configId)
        if strOk and type(importStr) == "string" and importStr ~= "" then
            loadouts[#loadouts + 1] = {
                configId = configId,
                name = (infoOk and configInfo and configInfo.name) or ("Loadout " .. tostring(configId)),
                isActive = (configId == activeConfigId),
                importString = importStr,
            }
        end
    end

    WTFVaultCharDB.exports.talents = {
        capturedUtc = nowUtc,
        specId = specId,
        activeConfigId = activeConfigId,
        loadouts = loadouts,
    }
end

function ns:CollectActiveProfiles(nowUtc)
    local profiles = {}

    if LibStub then
        local ok, aceDB = pcall(LibStub, "AceDB-3.0", true)
        if ok and type(aceDB) == "table" and type(aceDB.db_registry) == "table" then
            local aceProfiles = {}
            for db in pairs(aceDB.db_registry) do
                if type(db) == "table" and type(db.GetCurrentProfile) == "function" then
                    local svName = db.sv and rawget(db, "keys") and db.keys.profile or nil
                    local profOk, profName = pcall(db.GetCurrentProfile, db)
                    if profOk and type(profName) == "string" and profName ~= "" then
                        local label = tostring(db.svName or svName or "AceDB")
                        aceProfiles[#aceProfiles + 1] = {
                            source = "AceDB-3.0",
                            profile = profName,
                            hint = label,
                        }
                    end
                end
            end
            profiles.aceDB = aceProfiles
        end
    end

    local known = {}
    if type(_G.ElvDB) == "table" and type(_G.ElvDB.profileKeys) == "table" then
        known.ElvUI = true
    end
    if type(_G._detalhes_global) == "table" then
        known.Details = true
    end
    if type(_G.PlaterDB) == "table" then
        known.Plater = true
    end
    if type(_G.BigWigs3DB) == "table" then
        known.BigWigs = true
    end
    if type(_G.DBM_AllSavedOptions) == "table" then
        known.DBM = true
    end
    if type(_G.CellDB) == "table" then
        known.Cell = true
    end

    profiles.detectedAddons = known
    profiles.capturedUtc = nowUtc
    WTFVaultCharDB.exports.profiles = profiles
end
