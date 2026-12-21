local _, ns = ...

local function SafeMeta(addonIndex, field)
    local ok, val = pcall(C_AddOns.GetAddOnMetadata, addonIndex, field)
    if ok and val and val ~= "" then
        return val
    end
    return nil
end

local function Round1(v)
    if type(v) ~= "number" then
        return 0
    end
    return math.floor(v * 10 + 0.5) / 10
end

function ns:GetCurrentProfileKey()
    local name, fullRealm = UnitFullName("player")
    local realm = GetRealmName() or fullRealm or "Unknown"
    return (name or "Unknown") .. " - " .. realm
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
    local moneyCopper = (GetMoney and GetMoney()) or 0

    local ilvlOverall, ilvlEquipped = 0, 0
    if GetAverageItemLevel then
        local ok, avg, eq = pcall(GetAverageItemLevel)
        if ok then
            ilvlOverall = Round1(avg or 0)
            ilvlEquipped = Round1(eq or 0)
        end
    end

    local guildName = nil
    if GetGuildInfo then
        local ok, g = pcall(GetGuildInfo, "player")
        if ok and g and g ~= "" then
            guildName = g
        end
    end

    local zoneName = ""
    if GetRealZoneText then
        zoneName = GetRealZoneText() or ""
    end
    if zoneName == "" and GetZoneText then
        zoneName = GetZoneText() or ""
    end

    local specIndex = nil
    if C_SpecializationInfo and C_SpecializationInfo.GetSpecialization then
        local ok, idx = pcall(C_SpecializationInfo.GetSpecialization)
        if ok then specIndex = idx end
    elseif GetSpecialization then
        local ok, idx = pcall(GetSpecialization)
        if ok then specIndex = idx end
    end
    local specId, specName = 0, ""
    if specIndex then
        if C_SpecializationInfo and C_SpecializationInfo.GetSpecializationInfo then
            local ok, id, sName = pcall(C_SpecializationInfo.GetSpecializationInfo, specIndex)
            if ok then
                specId = id or 0
                specName = sName or ""
            end
        elseif GetSpecializationInfo then
            local ok, id, sName = pcall(GetSpecializationInfo, specIndex)
            if ok then
                specId = id or 0
                specName = sName or ""
            end
        end
    end

    local charKey = normalizedRealm .. "-" .. (name or "Unknown")
    local prev = WTFVaultDB.characters[charKey]
    local firstSeenUtc = (type(prev) == "table" and prev.firstSeenUtc) or nowUtc
    local isNewChar = (type(prev) == "table" and prev.isNewCharacter) or (not WTFVaultCharDB.initialized)

    local record = {
        guid = guid or "",
        name = name or "Unknown",
        realm = realm,
        normalizedRealm = normalizedRealm,
        profileKey = (name or "Unknown") .. " - " .. realm,
        classFile = classFile or "UNKNOWN",
        classId = classId or 0,
        raceFile = raceFile or "",
        faction = faction,
        level = level,
        moneyCopper = moneyCopper,
        ilvlOverall = ilvlOverall,
        ilvlEquipped = ilvlEquipped,
        guildName = guildName,
        zoneName = zoneName,
        specId = specId,
        specName = specName,
        firstSeenUtc = firstSeenUtc,
        isNewCharacter = isNewChar,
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
