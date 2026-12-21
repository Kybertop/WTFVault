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

local function CollectMountsSnapshot(nowUtc)
    if not C_MountJournal or not C_MountJournal.GetMountIDs or not C_MountJournal.GetMountInfoByID then
        return nil, nil
    end
    local okIds, mountIDs = pcall(C_MountJournal.GetMountIDs)
    if not okIds or type(mountIDs) ~= "table" then
        return nil, nil
    end
    local collected = {}
    for _, mountID in ipairs(mountIDs) do
        local okInfo, _, _, _, _, _, _, _, _, _, _, isCollected = pcall(C_MountJournal.GetMountInfoByID, mountID)
        if okInfo and isCollected then
            collected[#collected + 1] = mountID
        end
    end
    if type(WTFVaultDB.accountCollections) ~= "table" then
        WTFVaultDB.accountCollections = {}
    end
    WTFVaultDB.accountCollections.collectedMountIds = collected
    WTFVaultDB.accountCollections.mountCount = #collected
    WTFVaultDB.accountCollections.capturedUtc = nowUtc
    return #collected, collected
end

local function CollectTitlesSnapshot()
    local currentTitle = nil
    local knownTitles = {}
    if GetCurrentTitle and GetTitleName then
        local okCur, curId = pcall(GetCurrentTitle)
        if okCur and type(curId) == "number" and curId > 0 then
            local okName, tName = pcall(GetTitleName, curId)
            if okName and type(tName) == "string" and tName ~= "" then
                currentTitle = strtrim(tName)
            end
        end
    end
    if GetNumTitles and IsTitleKnown and GetTitleName then
        local okNum, numTitles = pcall(GetNumTitles)
        if okNum and type(numTitles) == "number" then
            for i = 1, numTitles do
                local okKnown, known = pcall(IsTitleKnown, i)
                if okKnown and known then
                    local okName, tName = pcall(GetTitleName, i)
                    if okName and type(tName) == "string" and tName ~= "" then
                        knownTitles[#knownTitles + 1] = {
                            id = i,
                            name = strtrim(tName),
                        }
                    end
                end
            end
        end
    end
    return currentTitle, knownTitles
end

local function CollectEquippedTransmog()
    local visibleSlots = { 1, 3, 4, 5, 6, 7, 8, 9, 10, 15, 16, 17, 19 }
    local equipped = {}
    for _, invSlot in ipairs(visibleSlots) do
        local okItem, itemID = pcall(GetInventoryItemID, "player", invSlot)
        if not okItem then itemID = nil end
        local appliedSourceID = 0
        local baseSourceID = 0
        local isHideVisual = false

        if TransmogUtil and TransmogUtil.GetTransmogLocation and C_Transmog and C_Transmog.GetSlotVisualInfo then
            local okLoc, loc = pcall(
                TransmogUtil.GetTransmogLocation,
                invSlot,
                Enum.TransmogType.Appearance,
                Enum.TransmogModification.Main
            )
            if okLoc and loc then
                local okVis, infoOrBase, _, legacyApplied, _, _, _, legacyHide = pcall(C_Transmog.GetSlotVisualInfo, loc)
                if okVis then
                    if type(infoOrBase) == "table" then
                        -- Midnight 12.0+ table return (TransmogSlotVisualInfo)
                        baseSourceID = infoOrBase.baseSourceID or 0
                        appliedSourceID = infoOrBase.appliedSourceID or 0
                        isHideVisual = infoOrBase.isHideVisual == true
                    elseif type(infoOrBase) == "number" then
                        baseSourceID = infoOrBase
                        appliedSourceID = legacyApplied or 0
                        isHideVisual = legacyHide == true
                    end
                end
            end
        end

        local equipLoc = ""
        if itemID and C_Item and C_Item.GetItemInfoInstant then
            local okInst, _, _, _, eLoc = pcall(C_Item.GetItemInfoInstant, itemID)
            if okInst and type(eLoc) == "string" then
                equipLoc = eLoc
            end
        end

        local sourceID = (appliedSourceID and appliedSourceID > 0) and appliedSourceID or (baseSourceID or 0)
        if itemID or sourceID > 0 or isHideVisual then
            equipped[invSlot] = {
                itemID = itemID or 0,
                sourceID = sourceID,
                hidden = isHideVisual == true,
                equipLoc = equipLoc,
            }
        end
    end
    return equipped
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
    local _, raceFile, raceId = UnitRace("player")
    local sexId = (UnitSex and UnitSex("player")) or 2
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

    local achievementPoints = 0
    if GetTotalAchievementPoints then
        local ok, pts = pcall(GetTotalAchievementPoints)
        if ok and type(pts) == "number" then
            achievementPoints = pts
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

    local mountCount = CollectMountsSnapshot(nowUtc)
    local currentTitle, knownTitles = CollectTitlesSnapshot()
    local equippedTransmog = CollectEquippedTransmog()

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
        raceId = raceId or 0,
        sexId = sexId or 2,
        faction = faction,
        level = level,
        moneyCopper = moneyCopper,
        ilvlOverall = ilvlOverall,
        ilvlEquipped = ilvlEquipped,
        achievementPoints = achievementPoints,
        mountCount = mountCount,
        currentTitle = currentTitle,
        knownTitles = knownTitles,
        equippedTransmog = equippedTransmog,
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
