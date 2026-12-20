local _, ns = ...

local function SafeMeta(addonIndex, field)
    local ok, val = pcall(C_AddOns.GetAddOnMetadata, addonIndex, field)
    if ok and val and val ~= "" then
        return val
    end
    return nil
end

function ns:CollectCharacterMetadata(nowUtc)
    local guid = UnitGUID("player")
    local name, realm = UnitFullName("player")
    realm = realm or GetRealmName() or "Unknown"
    local normalizedRealm = GetNormalizedRealmName() or realm:gsub("%s+", "")
    local _, classFile, classId = UnitClass("player")
    local _, raceFile = UnitRace("player")
    local faction = UnitFactionGroup("player") or "Neutral"
    local level = UnitLevel("player") or 0

    local specIndex = C_SpecializationInfo and C_SpecializationInfo.GetSpecialization and C_SpecializationInfo.GetSpecialization() or GetSpecialization()
    local specId, specName = 0, ""
    if specIndex then
        if C_SpecializationInfo and C_SpecializationInfo.GetSpecializationInfo then
            local id, sName = C_SpecializationInfo.GetSpecializationInfo(specIndex)
            specId = id or 0
            specName = sName or ""
        else
            local id, sName = GetSpecializationInfo(specIndex)
            specId = id or 0
            specName = sName or ""
        end
    end

    local charKey = normalizedRealm .. "-" .. (name or "Unknown")
    local record = {
        guid = guid or "",
        name = name or "Unknown",
        realm = realm,
        normalizedRealm = normalizedRealm,
        classFile = classFile or "UNKNOWN",
        classId = classId or 0,
        raceFile = raceFile or "",
        faction = faction,
        level = level,
        specId = specId,
        specName = specName,
        lastSeenUtc = nowUtc,
    }

    WTFVaultDB.characters[charKey] = record
    WTFVaultCharDB.character = record
end

function ns:CollectInstalledAddOns(nowUtc)
    local numAddOns = C_AddOns.GetNumAddOns()
    local playerName = UnitName("player")
    local items = {}

    for i = 1, numAddOns do
        local name, title, _, loadable = C_AddOns.GetAddOnInfo(i)
        if name then
            local enableState = C_AddOns.GetAddOnEnableState(i, playerName)
            items[name] = {
                name = name,
                title = title or name,
                enabled = enableState ~= 0,
                enableState = enableState or 0,
                loadable = loadable and true or false,
                version = SafeMeta(i, "Version"),
                author = SafeMeta(i, "Author"),
                curseId = SafeMeta(i, "X-Curse-Project-ID"),
                wagoId = SafeMeta(i, "X-Wago-ID"),
                savedVariables = SafeMeta(i, "SavedVariables"),
                savedVariablesPerCharacter = SafeMeta(i, "SavedVariablesPerCharacter"),
            }
        end
    end

    WTFVaultDB.addons = {
        capturedUtc = nowUtc,
        count = numAddOns,
        items = items,
    }
end
