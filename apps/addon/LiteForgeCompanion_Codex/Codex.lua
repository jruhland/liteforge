-- LiteForgeCompanion_Codex: Disableable child addon for passive out-of-combat Codex discovery,
-- Auction House catalog back-scanning, character completed-quest back-scanning, and zone map capture.
local LFC = _G.LiteForgeCompanionCore
if not LFC then return end

local getClientTocVersion = LFC.getClientTocVersion
local isForeverClient = LFC.isForeverClient
local getPlayerMapCoords = LFC.getPlayerMapCoords
local isRestrictedApiClient = LFC.isRestrictedApiClient or isForeverClient
local isInRestrictedInstance = LFC.isInRestrictedInstance or function() return false end
local isSecretValue = LFC.isSecretValue or function() return false end
local isSafeString = LFC.isSafeString or function(v) return type(v) == "string" end
local isSafeNumber = LFC.isSafeNumber or function(v) return type(v) == "number" end

-- Forward declarations for functions referenced across handlers
local recordCodexSpellById

-- ============================================================================
-- Passive & Back-Scanned Global Codex Collector
-- Writes purely to local disk (`WTF/Account/.../SavedVariables/LiteForgeCompanion.lua`)
-- so players accumulate discoveries offline and catch up automatically when
-- LiteForge Desktop syncs under a signed-in Battle.net account.
-- ============================================================================

local MAX_CODEX_ITEMS = 30000
local MAX_CODEX_NPCS = 12000
local MAX_CODEX_QUESTS = 12000
local MAX_CODEX_OBJECTS = 6000
local MAX_CODEX_SPELLS = 8000
local MAX_CODEX_RECIPES = 1500
local MAX_BACKSCAN_QUEUE = 25000
local TRIM_EVICT_BATCH = 250
local NPC_GUID_COOLDOWN_SEC = 15
local BACKSCAN_TICK_SEC = 0.5
local BACKSCAN_ITEM_BUDGET = 20
local BACKSCAN_QUEST_BUDGET = 10
local lastQuestLogScanAt = 0
local seenCombatNpcSpells = {}
local seenChatLinks = {}
local lastMailScanAt = 0
local lastGuildBankScanAt = 0

local seenLootGuids = {}
local seenNpcGuidAt = {}
local lastUnitScanAt = 0
local lastHoveredItemLink = nil
local lastHoveredWorldObjectName = nil
local lastHoveredWorldObjectAt = 0
local passiveSweepPending = false
local lastPassiveSweepAt = 0
local codexScanTip = nil

-- Cached client metadata (avoid calling APIs on every single write)
local cachedFlavor = nil
local cachedToc = nil
local cachedRealm = nil

-- O(1) tracked entry counts per Codex table (lazily seeded once per table)
local codexMapCounts = setmetatable({}, { __mode = "k" })

-- O(1) head-indexed background back-scan queues (paused automatically in combat)
local pendingItemQueue = {}
local itemQueueHead = 1
local queuedItemSet = {}
local itemAttemptCount = {}
local pendingItemRetries = {}

local pendingQuestQueue = {}
local questQueueHead = 1
local queuedQuestSet = {}
local questAttemptCount = {}
local pendingQuestRetries = {}

local backscanTicker = nil
local ahDatabaseHarvested = false

local function isPlayerInCombat()
  if InCombatLockdown and InCombatLockdown() then return true end
  if UnitAffectingCombat and UnitAffectingCombat("player") then return true end
  return false
end

local function detectClientFlavorTag()
  if isForeverClient() then return "forever" end
  local toc = getClientTocVersion()
  if toc >= 100000 then return "retail" end
  if toc >= 30000 then return "classic" end
  if toc >= 20000 then return "classic_anniversary" end
  return "classic_era"
end

local function refreshCachedClientMeta()
  cachedFlavor = detectClientFlavorTag()
  cachedToc = getClientTocVersion()
  local realm = GetRealmName and GetRealmName()
  if type(realm) == "string" and realm ~= "" then
    cachedRealm = realm
  end
end

local function ensureCodexStore()
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = { schemaVersion = 3, characters = {} }
  end
  if type(LiteForgeCompanionDB.codex) ~= "table" then
    LiteForgeCompanionDB.codex = {}
  end
  local cx = LiteForgeCompanionDB.codex
  if not cachedFlavor or not cachedToc then
    refreshCachedClientMeta()
  end
  cx.flavor = cachedFlavor
  cx.toc = cachedToc
  if cachedRealm and cachedRealm ~= "" then
    cx.realm = cachedRealm
  elseif cx.realm == nil then
    cx.realm = ""
  end
  if type(cx.items) ~= "table" then cx.items = {} end
  if type(cx.quests) ~= "table" then cx.quests = {} end
  if type(cx.npcs) ~= "table" then cx.npcs = {} end
  if type(cx.objects) ~= "table" then cx.objects = {} end
  if type(cx.spells) ~= "table" then cx.spells = {} end
  if type(cx.recipes) ~= "table" then cx.recipes = {} end
  if type(cx.zoneMaps) ~= "table" then cx.zoneMaps = {} end
  return cx
end

local function countTableKeys(tbl)
  if type(tbl) ~= "table" then return 0 end
  local n = 0
  for _ in pairs(tbl) do n = n + 1 end
  codexMapCounts[tbl] = n
  return n
end

-- O(1) amortized eviction: only scans the table when count exceeds maxEntries + TRIM_EVICT_BATCH,
-- then removes a batch of the oldest entries in a single pass.
local function trimCodexMap(tbl, maxEntries, wasNew)
  if type(tbl) ~= "table" then return end
  local count = codexMapCounts[tbl]
  if count == nil then
    count = countTableKeys(tbl)
  elseif wasNew then
    count = count + 1
    codexMapCounts[tbl] = count
  end
  if count <= (maxEntries + TRIM_EVICT_BATCH) then
    return
  end

  local entries = {}
  local total = 0
  for k, v in pairs(tbl) do
    total = total + 1
    local ts = (type(v) == "table" and tonumber(v.ts)) or 0
    entries[total] = { k = k, ts = ts }
  end
  if total <= maxEntries then
    codexMapCounts[tbl] = total
    return
  end

  table.sort(entries, function(a, b) return a.ts < b.ts end)
  local toDrop = total - maxEntries
  for i = 1, toDrop do
    tbl[entries[i].k] = nil
  end
  codexMapCounts[tbl] = maxEntries
end

local function stripColorCodes(s)
  if not isSafeString(s) or s == "" then return "" end
  local clean = string.gsub(s, "|c%x%x%x%x%x%x%x%x", "")
  clean = string.gsub(clean, "|r", "")
  clean = string.gsub(clean, "^%s*(.-)%s*$", "%1")
  return clean
end

local function parseNpcIdFromGuid(guid)
  if not isSafeString(guid) or guid == "" then return nil end
  local nid = string.match(guid, "^Creature%-%d+%-%d+%-%d+%-%d+%-(%d+)%-")
    or string.match(guid, "^Vehicle%-%d+%-%d+%-%d+%-%d+%-(%d+)%-")
  local num = nid and tonumber(nid)
  if num and num > 0 then return num end
  return nil
end

local function parseObjectIdFromGuid(guid)
  if not isSafeString(guid) or guid == "" then return nil end
  local oid = string.match(guid, "^GameObject%-%d+%-%d+%-%d+%-%d+%-(%d+)%-")
  local num = oid and tonumber(oid)
  if num and num > 0 then return num end
  return nil
end

local function recordSpawnPin(entry, zone, px, py)
  if type(zone) ~= "string" or zone == "" or not px or not py or px <= 0 or py <= 0 then return end
  local rx = math.floor(px * 10 + 0.5) / 10
  local ry = math.floor(py * 10 + 0.5) / 10
  if not entry.x or entry.x == 0 then
    entry.x = rx
    entry.y = ry
  end
  if type(entry.spawns) ~= "table" then entry.spawns = {} end
  local gx = math.floor(rx * 2 + 0.5)
  local gy = math.floor(ry * 2 + 0.5)
  local skey = zone .. ":" .. tostring(gx) .. ":" .. tostring(gy)
  local sp = entry.spawns[skey]
  if sp then
    sp.c = (tonumber(sp.c) or 1) + 1
  else
    local cnt = 0
    for _ in pairs(entry.spawns) do cnt = cnt + 1 end
    if cnt < 64 then
      entry.spawns[skey] = { zone = zone, x = rx, y = ry, c = 1 }
    end
  end
end

local function parseItemIdFromLink(link)
  if isSafeNumber(link) and link > 0 then return math.floor(link) end
  if not isSafeString(link) then return nil end
  local iid = string.match(link, "item:(%d+)")
    or string.match(link, "^(%d+)$")
    or string.match(link, "^g:(%d+)")
    or string.match(link, "^(%d+):")
  local num = iid and tonumber(iid)
  if num and num > 0 and num < 5000000 then return math.floor(num) end
  return nil
end

local function getCodexScanTooltip()
  if isRestrictedApiClient() then return nil end
  if codexScanTip then return codexScanTip end
  if not CreateFrame or not WorldFrame then return nil end
  local ok, tip = pcall(function()
    local t = CreateFrame("GameTooltip", "LiteForgeCodexScanTip", nil, "GameTooltipTemplate")
    if t and t.SetOwner then
      t:SetOwner(WorldFrame, "ANCHOR_NONE")
    end
    return t
  end)
  if ok and tip then
    codexScanTip = tip
    return tip
  end
  return nil
end

local function extractTooltipInfoLines(ttData, startIdx, maxLines)
  if isSecretValue(ttData) or type(ttData) ~= "table" or type(ttData.lines) ~= "table" then
    return nil
  end
  local lines = {}
  local limit = math.min(maxLines or 24, #ttData.lines)
  for i = (startIdx or 2), limit do
    local entry = ttData.lines[i]
    if not isSecretValue(entry) and type(entry) == "table" then
      local cleanL = stripColorCodes(entry.leftText)
      local cleanR = stripColorCodes(entry.rightText)
      if cleanL ~= "" and cleanL ~= RETRIEVING_ITEM_INFO and cleanL ~= "Retrieving item information" and cleanL ~= RETRIEVING_DATA then
        if cleanR ~= "" then
          lines[#lines + 1] = cleanL .. "   " .. cleanR
        else
          lines[#lines + 1] = cleanL
        end
      end
    end
  end
  return (#lines > 0) and lines or nil
end

local function scanItemTooltipLines(itemId)
  if isPlayerInCombat() then return nil end
  -- Prefer modern zero-taint C_TooltipInfo API on WoW Forever (1.60.x) & Retail (10.0+/12.0+)
  if C_TooltipInfo and C_TooltipInfo.GetItemByID then
    local ok, ttData = pcall(C_TooltipInfo.GetItemByID, itemId)
    if ok and ttData then
      return extractTooltipInfoLines(ttData, 2, 24)
    end
    return nil
  end
  local tip = getCodexScanTooltip()
  if not tip or not tip.SetHyperlink or not tip.NumLines then return nil end
  local lines = {}
  pcall(function()
    tip:SetOwner(WorldFrame, "ANCHOR_NONE")
    tip:ClearLines()
    if tip.SetItemByID then
      tip:SetItemByID(itemId)
    else
      tip:SetHyperlink("item:" .. tostring(itemId))
    end
    local num = math.min(24, tonumber(tip:NumLines()) or 0)
    for i = 2, num do
      local leftFs = _G["LiteForgeCodexScanTipTextLeft" .. tostring(i)]
      local rightFs = _G["LiteForgeCodexScanTipTextRight" .. tostring(i)]
      local lt = leftFs and leftFs.GetText and leftFs:GetText()
      local rt = rightFs and rightFs.IsShown and rightFs:IsShown() and rightFs.GetText and rightFs:GetText()
      local cleanL = stripColorCodes(lt)
      local cleanR = stripColorCodes(rt)
      if cleanL ~= "" and cleanL ~= RETRIEVING_ITEM_INFO and cleanL ~= "Retrieving item information" then
        if cleanR ~= "" then
          lines[#lines + 1] = cleanL .. "   " .. cleanR
        else
          lines[#lines + 1] = cleanL
        end
      end
    end
  end)
  return (#lines > 0) and lines or nil
end

local function getInstantItemMeta(itemId)
  local fn = (C_Item and C_Item.GetItemInfoInstant) or GetItemInfoInstant
  if not fn then return nil, nil, nil, nil, nil, nil end
  local ok, _, itemType, itemSubType, itemEquipLoc, iconFdid, classID, subClassID = pcall(fn, itemId)
  if not ok then return nil, nil, nil, nil, nil, nil end
  return itemType, itemSubType, itemEquipLoc, iconFdid, classID, subClassID
end

local function isItemFullyCataloged(entry)
  return type(entry) == "table"
    and type(entry.name) == "string"
    and entry.name ~= ""
    and type(entry.icon) == "string"
    and entry.icon ~= ""
    and type(entry.lines) == "table"
    and #entry.lines > 0
end

local function recordCodexItem(linkOrId)
  local itemId = parseItemIdFromLink(linkOrId)
  if not itemId then return nil, false end
  local getInfo = GetItemInfo or (C_Item and C_Item.GetItemInfo)
  if not getInfo then return nil, false end

  local cx = ensureCodexStore()
  local key = tostring(itemId)
  local existing = cx.items[key]
  if isItemFullyCataloged(existing) then
    return itemId, true
  end

  local ok, name, _, quality, iLevel, reqLevel, itemType, itemSubType, _, equipLoc, icon, sellPrice, classID, subClassID =
    pcall(getInfo, itemId)
  if not ok or type(name) ~= "string" or name == "" then
    return itemId, false
  end

  local instType, instSubType, instEquip, instIcon, instCls, instSub = getInstantItemMeta(itemId)
  local finalIcon = (icon and tostring(icon) ~= "" and tostring(icon))
    or (instIcon and tostring(instIcon) ~= "" and tostring(instIcon))
    or (existing and existing.icon)
    or ""

  local lines = nil
  if not isPlayerInCombat() then
    lines = scanItemTooltipLines(itemId)
  end
  local finalLines = lines or (existing and existing.lines) or nil

  local wasNew = (existing == nil)
  cx.items[key] = {
    id = itemId,
    name = name,
    quality = tonumber(quality) or (existing and existing.quality) or 1,
    ilvl = tonumber(iLevel) or (existing and existing.ilvl) or 0,
    rlvl = tonumber(reqLevel) or (existing and existing.rlvl) or 0,
    type = tostring((itemType and itemType ~= "" and itemType) or instType or ""),
    subType = tostring((itemSubType and itemSubType ~= "" and itemSubType) or instSubType or ""),
    equipLoc = tostring((equipLoc and equipLoc ~= "" and equipLoc) or instEquip or ""),
    icon = finalIcon,
    sell = tonumber(sellPrice) or (existing and existing.sell) or 0,
    cls = tonumber(classID) or tonumber(instCls) or 0,
    sub = tonumber(subClassID) or tonumber(instSub) or 0,
    lines = finalLines,
    ts = (time and time()) or 0,
  }
  cx.updatedAt = (time and time()) or 0
  trimCodexMap(cx.items, MAX_CODEX_ITEMS, wasNew)
  return itemId, (type(finalLines) == "table" and #finalLines > 0)
end

-- ============================================================================
-- Zone Map Tile Capture (`C_Map.GetMapArtLayerTextures`)
-- ============================================================================

local function scanCurrentZoneMapArt()
  if not C_Map or not C_Map.GetBestMapForUnit or not C_Map.GetMapArtLayers or not C_Map.GetMapArtLayerTextures then
    return
  end
  local okM, uiMapId = pcall(C_Map.GetBestMapForUnit, "player")
  if not okM or type(uiMapId) ~= "number" or uiMapId <= 0 then return end

  local cx = ensureCodexStore()
  local key = tostring(uiMapId)
  if cx.zoneMaps[key] and type(cx.zoneMaps[key].tiles) == "table" and #cx.zoneMaps[key].tiles > 0 then
    return
  end

  local zoneName = ""
  if C_Map.GetMapInfo then
    local okI, info = pcall(C_Map.GetMapInfo, uiMapId)
    if okI and type(info) == "table" and type(info.name) == "string" then
      zoneName = info.name
    end
  end
  if zoneName == "" and GetRealZoneText then
    zoneName = tostring(GetRealZoneText() or "")
  end
  if zoneName == "" then return end

  local okL, layers = pcall(C_Map.GetMapArtLayers, uiMapId)
  local layer = (okL and type(layers) == "table") and layers[1] or nil
  local okT, textures = pcall(C_Map.GetMapArtLayerTextures, uiMapId, 1)
  if not layer or not okT or type(textures) ~= "table" or #textures == 0 then return end

  local tiles = {}
  for i = 1, math.min(64, #textures) do
    local fdid = tonumber(textures[i])
    if fdid and fdid > 0 then
      tiles[#tiles + 1] = math.floor(fdid)
    else
      tiles[#tiles + 1] = 0
    end
  end
  if #tiles == 0 then return end

  cx.zoneMaps[key] = {
    id = uiMapId,
    zone = zoneName,
    lw = tonumber(layer.layerWidth) or 1002,
    lh = tonumber(layer.layerHeight) or 668,
    tw = tonumber(layer.tileWidth) or 256,
    th = tonumber(layer.tileHeight) or 256,
    tiles = tiles,
    ts = (time and time()) or 0,
  }
  cx.updatedAt = (time and time()) or 0
end

-- ============================================================================
-- Background Back-Scanner Queue Engine (Items & Completed Quests)
-- ============================================================================

local ensureBackscanTicker -- forward decl

local function enqueueItemForBackscan(rawId)
  local itemId = parseItemIdFromLink(rawId)
  if not itemId then return false end
  if queuedItemSet[itemId] then return false end
  if (itemAttemptCount[itemId] or 0) >= 3 then return false end

  local cx = ensureCodexStore()
  if isItemFullyCataloged(cx.items[tostring(itemId)]) then
    return false
  end
  local pendingCount = #pendingItemQueue - itemQueueHead + 1
  if pendingCount >= MAX_BACKSCAN_QUEUE then
    return false
  end
  queuedItemSet[itemId] = true
  pendingItemQueue[#pendingItemQueue + 1] = itemId
  if ensureBackscanTicker then ensureBackscanTicker() end
  return true
end

local function isQuestCataloged(qEntry)
  return type(qEntry) == "table"
    and type(qEntry.name) == "string"
    and qEntry.name ~= ""
    and ((type(qEntry.obj) == "string" and qEntry.obj ~= "") or (type(qEntry.desc) == "string" and qEntry.desc ~= ""))
end

local function enqueueQuestForBackscan(rawQid)
  local qid = tonumber(rawQid)
  if not qid or qid <= 0 or qid >= 5000000 then return false end
  qid = math.floor(qid)
  if queuedQuestSet[qid] then return false end
  if (questAttemptCount[qid] or 0) >= 3 then return false end

  local cx = ensureCodexStore()
  if isQuestCataloged(cx.quests[tostring(qid)]) then
    return false
  end
  local pendingCount = #pendingQuestQueue - questQueueHead + 1
  if pendingCount >= MAX_BACKSCAN_QUEUE then
    return false
  end
  queuedQuestSet[qid] = true
  pendingQuestQueue[#pendingQuestQueue + 1] = qid
  if ensureBackscanTicker then ensureBackscanTicker() end
  return true
end

local function getCachedQuestTitleById(qid)
  if C_QuestLog then
    if C_QuestLog.GetTitleForQuestID then
      local ok, t = pcall(C_QuestLog.GetTitleForQuestID, qid)
      if ok and type(t) == "string" and t ~= "" then return t end
    end
    if C_QuestLog.GetQuestInfo then
      local ok, t = pcall(C_QuestLog.GetQuestInfo, qid)
      if ok and type(t) == "string" and t ~= "" then return t end
    end
  end
  if QuestUtils_GetQuestName then
    local ok, t = pcall(QuestUtils_GetQuestName, qid)
    if ok and type(t) == "string" and t ~= "" then return t end
  end
  return nil
end

local function scanQuestHyperlinkTooltip(qid)
  if isPlayerInCombat() then return nil, nil end
  -- Prefer modern zero-taint C_TooltipInfo API on WoW Forever (1.60.x) & Retail
  if C_TooltipInfo and C_TooltipInfo.GetHyperlink then
    local ok, ttData = pcall(C_TooltipInfo.GetHyperlink, "quest:" .. tostring(qid))
    if ok and not isSecretValue(ttData) and type(ttData) == "table" and type(ttData.lines) == "table" and #ttData.lines >= 1 then
      local first = ttData.lines[1]
      local t1 = (not isSecretValue(first) and type(first) == "table") and stripColorCodes(first.leftText) or ""
      local title = (t1 ~= "" and t1 ~= RETRIEVING_DATA and not string.find(string.lower(t1), "^retrieving")) and t1 or nil
      local body = extractTooltipInfoLines(ttData, 2, 18)
      return title, (body and table.concat(body, "\n") or nil)
    end
    return nil, nil
  end
  local tip = getCodexScanTooltip()
  if not tip or not tip.SetHyperlink or not tip.NumLines then return nil, nil end
  local title = nil
  local bodyLines = {}
  pcall(function()
    tip:SetOwner(WorldFrame, "ANCHOR_NONE")
    tip:ClearLines()
    tip:SetHyperlink("quest:" .. tostring(qid))
    local num = math.min(18, tonumber(tip:NumLines()) or 0)
    if num >= 1 then
      local f1 = _G["LiteForgeCodexScanTipTextLeft1"]
      local t1 = stripColorCodes(f1 and f1.GetText and f1:GetText())
      if t1 ~= "" and t1 ~= RETRIEVING_DATA and not string.find(string.lower(t1), "^retrieving") then
        title = t1
      end
    end
    for i = 2, num do
      local lf = _G["LiteForgeCodexScanTipTextLeft" .. tostring(i)]
      local lt = stripColorCodes(lf and lf.GetText and lf:GetText())
      if lt ~= "" and not string.find(string.lower(lt), "^retrieving") then
        bodyLines[#bodyLines + 1] = lt
      end
    end
  end)
  return title, (#bodyLines > 0 and table.concat(bodyLines, "\n") or nil)
end

local function recordCompletedQuestById(qid)
  if type(qid) ~= "number" or qid <= 0 then return false end
  local title = getCachedQuestTitleById(qid)
  local tipTitle, tipBody = scanQuestHyperlinkTooltip(qid)
  if (not title or title == "") and tipTitle and tipTitle ~= "" then
    title = tipTitle
  end
  if type(title) ~= "string" or title == "" then
    return false
  end

  local cx = ensureCodexStore()
  local key = tostring(qid)
  local qEntry = cx.quests[key] or { id = qid }
  qEntry.name = title

  -- Structured objectives from QuestCache when available
  if (not qEntry.obj or qEntry.obj == "") and C_QuestLog and C_QuestLog.GetQuestObjectives then
    local okO, objs = pcall(C_QuestLog.GetQuestObjectives, qid)
    if okO and type(objs) == "table" and #objs > 0 then
      local parts = {}
      for i = 1, math.min(8, #objs) do
        local o = objs[i]
        if type(o) == "table" and type(o.text) == "string" and o.text ~= "" then
          parts[#parts + 1] = stripColorCodes(o.text)
        end
      end
      if #parts > 0 then
        qEntry.obj = string.sub(table.concat(parts, " • "), 1, 500)
      end
    end
  end

  if tipBody and tipBody ~= "" then
    if not qEntry.obj or qEntry.obj == "" then
      qEntry.obj = string.sub(tipBody, 1, 500)
    elseif not qEntry.desc or qEntry.desc == "" then
      qEntry.desc = string.sub(tipBody, 1, 650)
    end
  end

  if (not qEntry.qlvl or qEntry.qlvl <= 0) and C_QuestLog and C_QuestLog.GetQuestDifficultyLevel then
    local okL, lvl = pcall(C_QuestLog.GetQuestDifficultyLevel, qid)
    if okL and type(lvl) == "number" and lvl > 0 then
      qEntry.qlvl = math.floor(lvl)
    end
  end

  if (not qEntry.xp or qEntry.xp <= 0) and GetQuestLogRewardXP then
    local okX, xp = pcall(GetQuestLogRewardXP, qid)
    if okX and type(xp) == "number" and xp > 0 then
      qEntry.xp = math.floor(xp)
    end
  end

  if (not qEntry.money or qEntry.money <= 0) and GetQuestLogRewardMoney then
    local okM, money = pcall(GetQuestLogRewardMoney, qid)
    if okM and type(money) == "number" and money > 0 then
      qEntry.money = math.floor(money)
    end
  end

  local wasNew = (cx.quests[key] == nil)
  qEntry.ts = (time and time()) or 0
  cx.quests[key] = qEntry
  cx.updatedAt = qEntry.ts
  trimCodexMap(cx.quests, MAX_CODEX_QUESTS, wasNew)
  return true
end

local function requestItemLoadFromServer(itemId)
  if C_Item and C_Item.RequestLoadItemDataByID then
    pcall(C_Item.RequestLoadItemDataByID, itemId)
  end
  -- Hidden SetHyperlink fallback only on legacy Classic clients without C_TooltipInfo
  if not isRestrictedApiClient() and not isPlayerInCombat() then
    local tip = getCodexScanTooltip()
    if tip and tip.SetHyperlink then
      pcall(function()
        tip:SetOwner(WorldFrame, "ANCHOR_NONE")
        tip:ClearLines()
        tip:SetHyperlink("item:" .. tostring(itemId))
      end)
    end
  end
end

local function requestQuestLoadFromServer(qid)
  if C_QuestLog and C_QuestLog.RequestLoadQuestByID then
    pcall(C_QuestLog.RequestLoadQuestByID, qid)
  end
  -- Hidden SetHyperlink fallback only on legacy Classic clients
  if not isRestrictedApiClient() and not isPlayerInCombat() then
    local tip = getCodexScanTooltip()
    if tip and tip.SetHyperlink then
      pcall(function()
        tip:SetOwner(WorldFrame, "ANCHOR_NONE")
        tip:ClearLines()
        tip:SetHyperlink("quest:" .. tostring(qid))
      end)
    end
  end
end

local function processBackscanTick()
  if not LFC.isModuleActive("codex") then return end
  if isPlayerInCombat() then return end

  local now = (GetTime and GetTime()) or 0

  -- Promote due retries back into the queues (no per-item C_Timer.After closure spam)
  local hasPendingItemRetries = false
  for itemId, dueAt in pairs(pendingItemRetries) do
    if now >= dueAt then
      pendingItemRetries[itemId] = nil
      local cx = ensureCodexStore()
      if not isItemFullyCataloged(cx.items[tostring(itemId)]) and (itemAttemptCount[itemId] or 0) < 3 then
        enqueueItemForBackscan(itemId)
      end
    else
      hasPendingItemRetries = true
    end
  end

  local hasPendingQuestRetries = false
  for qid, dueAt in pairs(pendingQuestRetries) do
    if now >= dueAt then
      pendingQuestRetries[qid] = nil
      local cx = ensureCodexStore()
      if not isQuestCataloged(cx.quests[tostring(qid)]) and (questAttemptCount[qid] or 0) < 3 then
        enqueueQuestForBackscan(qid)
      end
    else
      hasPendingQuestRetries = true
    end
  end

  -- 1. Process up to BACKSCAN_ITEM_BUDGET queued items per BACKSCAN_TICK_SEC tick
  local itemBudget = BACKSCAN_ITEM_BUDGET
  while itemBudget > 0 and itemQueueHead <= #pendingItemQueue do
    local itemId = pendingItemQueue[itemQueueHead]
    itemQueueHead = itemQueueHead + 1
    queuedItemSet[itemId] = nil
    itemBudget = itemBudget - 1

    local _, full = recordCodexItem(itemId)
    if not full then
      local tries = (itemAttemptCount[itemId] or 0) + 1
      itemAttemptCount[itemId] = tries
      if tries <= 2 then
        requestItemLoadFromServer(itemId)
        pendingItemRetries[itemId] = now + 2.5
        hasPendingItemRetries = true
      end
    end
  end

  -- 2. Process up to BACKSCAN_QUEST_BUDGET queued completed quests per BACKSCAN_TICK_SEC tick
  local questBudget = BACKSCAN_QUEST_BUDGET
  while questBudget > 0 and questQueueHead <= #pendingQuestQueue do
    local qid = pendingQuestQueue[questQueueHead]
    questQueueHead = questQueueHead + 1
    queuedQuestSet[qid] = nil
    questBudget = questBudget - 1

    local okRecorded = recordCompletedQuestById(qid)
    if not okRecorded then
      local tries = (questAttemptCount[qid] or 0) + 1
      questAttemptCount[qid] = tries
      if tries <= 2 then
        requestQuestLoadFromServer(qid)
        pendingQuestRetries[qid] = now + 3.0
        hasPendingQuestRetries = true
      end
    end
  end

  -- Compact & stop ticker automatically when queues and retries finish draining
  if itemQueueHead > #pendingItemQueue then
    pendingItemQueue = {}
    itemQueueHead = 1
  end
  if questQueueHead > #pendingQuestQueue then
    pendingQuestQueue = {}
    questQueueHead = 1
  end
  if #pendingItemQueue == 0 and #pendingQuestQueue == 0 and not hasPendingItemRetries and not hasPendingQuestRetries and backscanTicker then
    backscanTicker:Cancel()
    backscanTicker = nil
  end
end

ensureBackscanTicker = function()
  if backscanTicker or not (C_Timer and C_Timer.NewTicker) then return end
  if itemQueueHead > #pendingItemQueue
    and questQueueHead > #pendingQuestQueue
    and next(pendingItemRetries) == nil
    and next(pendingQuestRetries) == nil
  then
    return
  end
  backscanTicker = C_Timer.NewTicker(BACKSCAN_TICK_SEC, function()
    pcall(processBackscanTick)
  end)
end

-- ============================================================================
-- Auction House Database & Live Browse/Replicate Harvester
-- ============================================================================

local function harvestAuctionHouseDatabases()
  local cx = ensureCodexStore()
  local enqueued = 0

  -- 1. Desktop-injected queue (`LiteForgeCodexQueue.lua` from local Auctionator CBOR + server missing Market items)
  if type(LiteForgeCodexQueue) == "table" and type(LiteForgeCodexQueue.itemIds) == "table" then
    local qFlavor = LiteForgeCodexQueue.flavor
    if not qFlavor or qFlavor == "" or qFlavor == cx.flavor then
      for i = 1, #LiteForgeCodexQueue.itemIds do
        if enqueueItemForBackscan(LiteForgeCodexQueue.itemIds[i]) then
          enqueued = enqueued + 1
        end
      end
    end
  end

  -- 2. Live decoded Auctionator in-memory database (`Auctionator.Database.db` — works even with CBOR __dbversion 8!)
  if type(_G.Auctionator) == "table"
    and type(_G.Auctionator.Database) == "table"
    and type(_G.Auctionator.Database.db) == "table"
  then
    for itemKey, _ in pairs(_G.Auctionator.Database.db) do
      if enqueueItemForBackscan(itemKey) then
        enqueued = enqueued + 1
      end
    end
  end

  -- 3. Uncompressed legacy AUCTIONATOR_PRICE_DATABASE table keys (when non-CBOR table)
  if type(_G.AUCTIONATOR_PRICE_DATABASE) == "table" then
    for realmKey, realmTbl in pairs(_G.AUCTIONATOR_PRICE_DATABASE) do
      if type(realmKey) == "string" and string.sub(realmKey, 1, 2) ~= "__" and type(realmTbl) == "table" then
        for itemKey, _ in pairs(realmTbl) do
          if itemKey ~= "serialized" and itemKey ~= "version" then
            if enqueueItemForBackscan(itemKey) then
              enqueued = enqueued + 1
            end
          end
        end
      end
    end
  end

  -- 4. Aux addon item cache (`aux` / `aux_items`) if installed
  if type(_G.aux_items) == "table" then
    for itemKey, _ in pairs(_G.aux_items) do
      if enqueueItemForBackscan(itemKey) then
        enqueued = enqueued + 1
      end
    end
  end

  return enqueued
end

local function scanLiveAuctionHouseListings()
  if not LFC.isModuleActive("codex") then return end

  -- Classic / Forever / TBC / MoP AuctionFrame list & full ReplicateItems() dump
  if GetNumAuctionItems and GetAuctionItemLink then
    local okN, batch = pcall(GetNumAuctionItems, "list")
    local count = (okN and tonumber(batch)) or 0
    if count > 0 then
      local limit = math.min(count, 40000)
      local directBudget = (count <= 100 and not isPlayerInCombat()) and 25 or 0
      for i = 1, limit do
        local okL, link = pcall(GetAuctionItemLink, "list", i)
        if okL and link then
          if directBudget > 0 then
            local _, full = recordCodexItem(link)
            directBudget = directBudget - 1
            if not full then enqueueItemForBackscan(link) end
          else
            enqueueItemForBackscan(link)
          end
        end
      end
    end
  end

  -- Modern C_AuctionHouse browse & replicate results
  if C_AuctionHouse then
    if C_AuctionHouse.GetBrowseResults then
      local okB, results = pcall(C_AuctionHouse.GetBrowseResults)
      if okB and type(results) == "table" then
        for i = 1, math.min(#results, 2000) do
          local r = results[i]
          local iid = r and r.itemKey and r.itemKey.itemID
          if iid then enqueueItemForBackscan(iid) end
        end
      end
    end
    if C_AuctionHouse.GetNumReplicateItems and C_AuctionHouse.GetReplicateItemInfo then
      local okR, numRep = pcall(C_AuctionHouse.GetNumReplicateItems)
      local nRep = (okR and tonumber(numRep)) or 0
      for i = 0, math.min(nRep - 1, 45000) do
        local okI, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, itemID =
          pcall(C_AuctionHouse.GetReplicateItemInfo, i)
        if okI and type(itemID) == "number" and itemID > 0 then
          enqueueItemForBackscan(itemID)
        end
      end
    end
  end
end

-- ============================================================================
-- Character Completed-Quests Back-Scanner
-- ============================================================================

local function harvestCharacterCompletedQuests()
  local completedSet = {}
  local foundCount = 0

  -- 1. Modern / 1.15+ C_QuestLog.GetAllCompletedQuestIDs() -> array of quest IDs
  if C_QuestLog and C_QuestLog.GetAllCompletedQuestIDs then
    local okA, list = pcall(C_QuestLog.GetAllCompletedQuestIDs)
    if okA and type(list) == "table" then
      for i = 1, #list do
        local qid = tonumber(list[i])
        if qid and qid > 0 and not completedSet[qid] then
          completedSet[qid] = true
          foundCount = foundCount + 1
        end
      end
    end
  end

  -- 2. Classic / Forever GetQuestsCompleted() -> { [questID] = true }
  if GetQuestsCompleted then
    local okQ, tbl = pcall(GetQuestsCompleted)
    if okQ and type(tbl) == "table" then
      for k, v in pairs(tbl) do
        local qid = tonumber(k)
        if qid and qid > 0 and v and not completedSet[qid] then
          completedSet[qid] = true
          foundCount = foundCount + 1
        end
      end
    end
  end

  -- 3. Merge monotonically with character record `rec.quests.completedCsv` across all characters
  local rec = LFC.ensureCharacterRecord and LFC.ensureCharacterRecord() or nil
  if rec and type(rec.quests) == "table" and type(rec.quests.completedCsv) == "string" and rec.quests.completedCsv ~= "" then
    for tok in string.gmatch(rec.quests.completedCsv, "(%d+)") do
      local qid = tonumber(tok)
      if qid and qid > 0 and not completedSet[qid] then
        completedSet[qid] = true
        foundCount = foundCount + 1
      end
    end
  end

  if foundCount == 0 then return 0, 0 end

  local sortedIds = {}
  local enqueued = 0
  for qid in pairs(completedSet) do
    sortedIds[#sortedIds + 1] = qid
    if enqueueQuestForBackscan(qid) then
      enqueued = enqueued + 1
    end
  end
  table.sort(sortedIds)

  if rec and type(rec.quests) == "table" then
    local parts = {}
    for i = 1, #sortedIds do
      parts[i] = tostring(sortedIds[i])
    end
    rec.quests.completedCsv = table.concat(parts, ",")
    rec.quests.completedCount = #sortedIds
    rec.quests.updatedAt = (time and time()) or 0
  end

  return #sortedIds, enqueued
end

-- ============================================================================
-- NPCs, Loot, Vendors, Open Quests, Spells & Passive Player State
-- ============================================================================

local function recordCodexNpcUnit(unit)
  if not UnitGUID or not UnitName or not UnitExists then return nil end
  -- On WoW Forever (1.60.x) & Midnight (12.0+), never read live unit metadata in combat or instances
  if isRestrictedApiClient() and (isPlayerInCombat() or isInRestrictedInstance()) then
    return nil
  end
  local okE, exists = pcall(UnitExists, unit)
  if not okE or isSecretValue(exists) or not exists then return nil end
  if UnitIsPlayer then
    local okP, isPl = pcall(UnitIsPlayer, unit)
    if not okP or isSecretValue(isPl) or isPl then return nil end
  end
  local okG, guid = pcall(UnitGUID, unit)
  if not okG or not isSafeString(guid) then return nil end
  local npcId = parseNpcIdFromGuid(guid)
  if not npcId then return nil end

  -- Skip redundant NPC metadata/map/trim work for recently scanned GUIDs
  local now = (GetTime and GetTime()) or 0
  if seenNpcGuidAt[guid] and (now - seenNpcGuidAt[guid]) < NPC_GUID_COOLDOWN_SEC then
    local cxQuick = ensureCodexStore()
    return npcId, guid, cxQuick.npcs[tostring(npcId)]
  end

  local okN, name = pcall(UnitName, unit)
  if not okN or not isSafeString(name) or name == "" or name == "Unknown" then return nil end
  seenNpcGuidAt[guid] = now

  local cx = ensureCodexStore()
  local key = tostring(npcId)
  local wasNew = (cx.npcs[key] == nil)
  local entry = cx.npcs[key] or { id = npcId, kills = 0, drops = {}, vendor = {} }
  entry.name = name

  local okLv, rawLvl = UnitLevel and pcall(UnitLevel, unit) or false, nil
  local lvl = (okLv and isSafeNumber(rawLvl)) and rawLvl or 0
  if lvl > 0 then
    entry.minL = (entry.minL and entry.minL > 0) and math.min(entry.minL, lvl) or lvl
    entry.maxL = (entry.maxL and entry.maxL > 0) and math.max(entry.maxL, lvl) or lvl
  elseif lvl == -1 then
    entry.maxL = math.max(entry.maxL or 0, 63)
  end

  local okCl, rawCls = UnitClassification and pcall(UnitClassification, unit) or false, nil
  local cls = (okCl and isSafeString(rawCls)) and rawCls or "normal"
  if cls == "worldboss" or cls == "Boss" then entry.rank = 3
  elseif cls == "rareelite" then entry.rank = 2
  elseif cls == "rare" then entry.rank = 4
  elseif cls == "elite" then entry.rank = math.max(entry.rank or 0, 1)
  else entry.rank = entry.rank or 0 end

  if UnitCreatureType then
    local okC, ct = pcall(UnitCreatureType, unit)
    if okC and isSafeString(ct) and ct ~= "" and ct ~= "Not specified" then
      entry.ctype = ct
    end
  end
  if UnitHealthMax and not isRestrictedApiClient() then
    local okH, hp = pcall(UnitHealthMax, unit)
    if okH and isSafeNumber(hp) and hp > 100 then
      entry.maxHp = math.max(tonumber(entry.maxHp) or 0, math.floor(hp))
    end
  end
  if UnitFactionGroup then
    local okF, fg = pcall(UnitFactionGroup, unit)
    if okF and isSafeString(fg) and (fg == "Alliance" or fg == "Horde") then
      entry.fac = fg
    elseif UnitReaction then
      local okR, react = pcall(UnitReaction, "player", unit)
      if okR and isSafeNumber(react) then
        entry.fac = (react >= 4) and "Neutral" or "Hostile"
      end
    end
  end
  if (not entry.sub or entry.sub == "") and unit == "mouseover" and not isRestrictedApiClient() then
    local l2 = _G["GameTooltipTextLeft2"]
    local txt2 = l2 and l2.GetText and l2:GetText()
    if isSafeString(txt2) and txt2 ~= "" and not string.find(txt2, "^Level ") then
      local cleanSub = stripColorCodes(txt2)
      if #cleanSub > 1 and #cleanSub <= 48 then
        entry.sub = cleanSub
      end
    end
  end

  local curZone, _, px, py = getPlayerMapCoords()
  if type(curZone) == "string" and curZone ~= "" then
    entry.zone = curZone
    recordSpawnPin(entry, curZone, px, py)
  end
  entry.ts = (time and time()) or 0
  cx.npcs[key] = entry
  cx.updatedAt = entry.ts
  trimCodexMap(cx.npcs, MAX_CODEX_NPCS, wasNew)
  return npcId, guid, entry
end

local lastTradeSkillScanAt = 0

local function collectActiveQuestObjectiveText()
  local parts = {}
  if GetNumQuestLogEntries and GetQuestLogTitle then
    local okQ, numEntries = pcall(GetNumQuestLogEntries)
    local n = okQ and tonumber(numEntries) or 0
    for i = 1, math.min(n, 80) do
      local okT, _, _, _, isHeader, _, _, _, qid = pcall(GetQuestLogTitle, i)
      if okT and not isHeader and type(qid) == "number" and qid > 0 and GetQuestLogLeaderBoard and GetNumQuestLeaderBoards then
        local okL, nObj = pcall(GetNumQuestLeaderBoards, i)
        if okL and type(nObj) == "number" and nObj > 0 then
          for oi = 1, math.min(6, nObj) do
            local okD, desc = pcall(GetQuestLogLeaderBoard, oi, i)
            if okD and type(desc) == "string" and desc ~= "" then
              parts[#parts + 1] = string.lower(stripColorCodes(desc))
            end
          end
        end
      end
    end
  end
  return (#parts > 0) and table.concat(parts, "\n") or ""
end

local function isLootItemQuestRelated(itemId, link, objBlob)
  if not itemId then return false end
  if GetItemInfoInstant then
    local okI, _, _, _, _, _, classID = pcall(GetItemInfoInstant, itemId)
    if okI and tonumber(classID) == 12 then
      return true
    end
  end
  if objBlob and objBlob ~= "" and link then
    local itemName = string.match(link, "%[(.-)%]")
    if itemName and #itemName >= 3 then
      if string.find(objBlob, string.lower(itemName), 1, true) then
        return true
      end
    end
  end
  return false
end

local function scanCodexLoot()
  if not GetNumLootItems then return end
  local num = tonumber(GetNumLootItems()) or 0
  if num <= 0 then return end

  local cx = ensureCodexStore()
  local objBlob = collectActiveQuestObjectiveText()
  local countedCorpseGuids = {}
  local countedQuestNpcGuids = {}
  local countedQuestObjGuids = {}
  local fallbackNpcId, fallbackGuid = nil, nil
  if not (isRestrictedApiClient() and (isPlayerInCombat() or isInRestrictedInstance())) then
    if UnitGUID and UnitExists and UnitExists("target") and UnitIsDead and UnitIsDead("target") then
      local okG, g = pcall(UnitGUID, "target")
      if okG and isSafeString(g) then
        fallbackGuid = g
        fallbackNpcId = parseNpcIdFromGuid(fallbackGuid)
        if fallbackNpcId then
          recordCodexNpcUnit("target")
        end
      end
    end
  end

  local curZone, _, px, py = getPlayerMapCoords()
  local nowT = (GetTime and GetTime()) or 0
  local recentObjName = (lastHoveredWorldObjectName and (nowT - lastHoveredWorldObjectAt) <= 12.0) and lastHoveredWorldObjectName or nil

  for slot = 1, num do
    local link = GetLootSlotLink and GetLootSlotLink(slot)
    local itemId = link and recordCodexItem(link)
    local isQuestItem = isLootItemQuestRelated(itemId, link, objBlob)
    local slotHandled = false
    if GetLootSourceInfo then
      local okS, s1, s2, s3, s4 = pcall(GetLootSourceInfo, slot)
      if okS and isSafeString(s1) then
        local sources = { { s1, s2 }, { s3, s4 } }
        for _, pair in ipairs(sources) do
          local sGuid = isSafeString(pair[1]) and pair[1] or nil
          local nid = parseNpcIdFromGuid(sGuid)
          local oid = (not nid) and parseObjectIdFromGuid(sGuid) or nil
          if nid then
            slotHandled = true
            local nKey = tostring(nid)
            local nEntry = cx.npcs[nKey] or { id = nid, name = "", kills = 0, drops = {}, vendor = {}, ts = (time and time()) or 0 }
            cx.npcs[nKey] = nEntry
            local npcMatchedQuest = (objBlob ~= "" and type(nEntry.name) == "string" and #nEntry.name >= 3 and string.find(objBlob, string.lower(nEntry.name), 1, true) ~= nil)
            if not seenLootGuids[sGuid] and not countedCorpseGuids[sGuid] then
              countedCorpseGuids[sGuid] = true
              nEntry.kills = (tonumber(nEntry.kills) or 0) + 1
            end
            if not seenLootGuids[sGuid] and (isQuestItem or npcMatchedQuest) and not countedQuestNpcGuids[sGuid] then
              countedQuestNpcGuids[sGuid] = true
              nEntry.qKills = (tonumber(nEntry.qKills) or 0) + 1
            end
            if itemId and not seenLootGuids[sGuid] then
              if type(nEntry.drops) ~= "table" then nEntry.drops = {} end
              local ik = tostring(itemId)
              nEntry.drops[ik] = (tonumber(nEntry.drops[ik]) or 0) + 1
              if isQuestItem then
                if type(nEntry.qDrops) ~= "table" then nEntry.qDrops = {} end
                nEntry.qDrops[ik] = (tonumber(nEntry.qDrops[ik]) or 0) + 1
              end
            end
            nEntry.ts = (time and time()) or 0
          elseif oid then
            slotHandled = true
            local oKey = tostring(oid)
            local oEntry = cx.objects[oKey] or { id = oid, name = "", opens = 0, drops = {}, ts = (time and time()) or 0 }
            if (not oEntry.name or oEntry.name == "") and recentObjName then
              oEntry.name = recentObjName
            end
            if type(curZone) == "string" and curZone ~= "" then
              oEntry.zone = curZone
              recordSpawnPin(oEntry, curZone, px, py)
            end
            local objMatchedQuest = (objBlob ~= "" and type(oEntry.name) == "string" and #oEntry.name >= 3 and string.find(objBlob, string.lower(oEntry.name), 1, true) ~= nil)
            if not seenLootGuids[sGuid] and not countedCorpseGuids[sGuid] then
              countedCorpseGuids[sGuid] = true
              oEntry.opens = (tonumber(oEntry.opens) or 0) + 1
            end
            if not seenLootGuids[sGuid] and (isQuestItem or objMatchedQuest) and not countedQuestObjGuids[sGuid] then
              countedQuestObjGuids[sGuid] = true
              oEntry.qOpens = (tonumber(oEntry.qOpens) or 0) + 1
            end
            if itemId and not seenLootGuids[sGuid] then
              if type(oEntry.drops) ~= "table" then oEntry.drops = {} end
              local ik = tostring(itemId)
              oEntry.drops[ik] = (tonumber(oEntry.drops[ik]) or 0) + 1
              if isQuestItem then
                if type(oEntry.qDrops) ~= "table" then oEntry.qDrops = {} end
                oEntry.qDrops[ik] = (tonumber(oEntry.qDrops[ik]) or 0) + 1
              end
            end
            oEntry.ts = (time and time()) or 0
            local oWasNew = (cx.objects[oKey] == nil)
            cx.objects[oKey] = oEntry
            trimCodexMap(cx.objects, MAX_CODEX_OBJECTS, oWasNew)
          end
        end
      end
    end

    if not slotHandled and fallbackNpcId and fallbackGuid and not seenLootGuids[fallbackGuid] then
      local nEntry = cx.npcs[tostring(fallbackNpcId)]
      if nEntry then
        local npcMatchedQuest = (objBlob ~= "" and type(nEntry.name) == "string" and #nEntry.name >= 3 and string.find(objBlob, string.lower(nEntry.name), 1, true) ~= nil)
        if not countedCorpseGuids[fallbackGuid] then
          countedCorpseGuids[fallbackGuid] = true
          nEntry.kills = (tonumber(nEntry.kills) or 0) + 1
        end
        if (isQuestItem or npcMatchedQuest) and not countedQuestNpcGuids[fallbackGuid] then
          countedQuestNpcGuids[fallbackGuid] = true
          nEntry.qKills = (tonumber(nEntry.qKills) or 0) + 1
        end
        if itemId then
          if type(nEntry.drops) ~= "table" then nEntry.drops = {} end
          local ik = tostring(itemId)
          nEntry.drops[ik] = (tonumber(nEntry.drops[ik]) or 0) + 1
          if isQuestItem then
            if type(nEntry.qDrops) ~= "table" then nEntry.qDrops = {} end
            nEntry.qDrops[ik] = (tonumber(nEntry.qDrops[ik]) or 0) + 1
          end
        end
      end
    end
  end

  for g, _ in pairs(countedCorpseGuids) do
    seenLootGuids[g] = true
  end
  if fallbackGuid and not GetLootSourceInfo then
    seenLootGuids[fallbackGuid] = true
  end
  cx.updatedAt = (time and time()) or 0
end

local function scanCodexTradeSkill()
  if not LFC.isModuleActive("codex") or isPlayerInCombat() then return end
  if not GetNumTradeSkills or not GetTradeSkillInfo or not GetTradeSkillLine then return end
  local now = (GetTime and GetTime()) or 0
  if (now - lastTradeSkillScanAt) < 1.5 then return end
  lastTradeSkillScanAt = now

  local okL, profName = pcall(GetTradeSkillLine)
  if not okL or type(profName) ~= "string" or profName == "" or profName == "UNKNOWN" then return end
  local okN, numSkills = pcall(GetNumTradeSkills)
  local n = okN and tonumber(numSkills) or 0
  if n <= 0 then return end

  local cx = ensureCodexStore()
  local ts = (time and time()) or 0
  local updatedAny = false

  for i = 1, math.min(n, 400) do
    local okI, skillName, skillType = pcall(GetTradeSkillInfo, i)
    if okI and type(skillName) == "string" and skillName ~= "" and skillType ~= "header" then
      local rLink = GetTradeSkillRecipeLink and GetTradeSkillRecipeLink(i) or nil
      local spellId = rLink and tonumber(string.match(rLink, "enchant:(%d+)") or string.match(rLink, "spell:(%d+)")) or nil
      if spellId and spellId > 0 then
        local outLink = GetTradeSkillItemLink and GetTradeSkillItemLink(i) or nil
        local outId = outLink and recordCodexItem(outLink) or 0
        local outCnt = 1
        if GetTradeSkillNumMade then
          local okM, minMade, maxMade = pcall(GetTradeSkillNumMade, i)
          if okM and tonumber(minMade) and tonumber(minMade) > 0 then
            outCnt = math.floor(tonumber(maxMade) and ((tonumber(minMade) + tonumber(maxMade)) / 2) or tonumber(minMade))
            if outCnt < 1 then outCnt = 1 end
          end
        end
        local reagents = {}
        local nReag = GetTradeSkillNumReagents and (tonumber(GetTradeSkillNumReagents(i)) or 0) or 0
        for ri = 1, math.min(nReag, 12) do
          local reLink = GetTradeSkillReagentItemLink and GetTradeSkillReagentItemLink(i, ri) or nil
          local reId = reLink and recordCodexItem(reLink) or nil
          if reId and reId > 0 then
            local _, _, reCount = GetTradeSkillReagentInfo(i, ri)
            reagents[tostring(reId)] = math.max(1, tonumber(reCount) or 1)
          end
        end
        local rk = tostring(spellId)
        local rWasNew = (cx.recipes[rk] == nil)
        cx.recipes[rk] = {
          id = spellId,
          name = skillName,
          prof = profName,
          outId = outId or 0,
          outCnt = outCnt,
          reagents = reagents,
          ts = ts,
        }
        trimCodexMap(cx.recipes, MAX_CODEX_RECIPES, rWasNew)
        updatedAny = true
      end
    end
  end
  if updatedAny then
    cx.updatedAt = ts
  end
end

local function scanCodexMerchant()
  if not GetMerchantNumItems then return end
  local npcId, _, nEntry = recordCodexNpcUnit("npc")
  if not npcId or not nEntry then
    npcId, _, nEntry = recordCodexNpcUnit("target")
  end
  local cx = ensureCodexStore()
  local ts = (time and time()) or 0
  local updatedAny = false
  local num = math.min(200, tonumber(GetMerchantNumItems()) or 0)
  for i = 1, num do
    local link = GetMerchantItemLink and GetMerchantItemLink(i)
    local itemId, full = nil, false
    if link then
      itemId, full = recordCodexItem(link)
      if itemId and not full then enqueueItemForBackscan(itemId) end
    end
    if itemId and nEntry and GetMerchantItemInfo then
      local okI, _, _, price, quantity = pcall(GetMerchantItemInfo, i)
      if okI then
        if type(nEntry.vendor) ~= "table" then nEntry.vendor = {} end
        local rawPrice = (type(price) == "number" and price > 0) and price or 0
        local unitPrice = (rawPrice > 0 and type(quantity) == "number" and quantity > 1)
          and math.floor(rawPrice / quantity + 0.5)
          or rawPrice
        local key = tostring(itemId)
        if nEntry.vendor[key] == nil or (unitPrice > 0 and nEntry.vendor[key] ~= unitPrice) then
          nEntry.vendor[key] = unitPrice
          updatedAny = true
        end
        -- Capture alternate token/badge/mark currency costs (item --currency_for--> item)
        if GetMerchantItemCostInfo and GetMerchantItemCostItem then
          local okC, numCost = pcall(GetMerchantItemCostInfo, i)
          if okC and type(numCost) == "number" and numCost > 0 then
            for ci = 1, math.min(numCost, 5) do
              local okCi, _, cVal, cLink = pcall(GetMerchantItemCostItem, i, ci)
              if okCi and cLink then
                local cItemId, cFull = recordCodexItem(cLink)
                if cItemId and not cFull then enqueueItemForBackscan(cItemId) end
                if cItemId and cItemId > 0 then
                  if type(nEntry.currencyCosts) ~= "table" then nEntry.currencyCosts = {} end
                  if type(nEntry.currencyCosts[key]) ~= "table" then nEntry.currencyCosts[key] = {} end
                  local qty = math.max(1, math.floor(tonumber(cVal) or 1))
                  if nEntry.currencyCosts[key][tostring(cItemId)] ~= qty then
                    nEntry.currencyCosts[key][tostring(cItemId)] = qty
                    updatedAny = true
                  end
                end
              end
            end
          end
        end
      end
    end
  end
  if updatedAny and nEntry then
    nEntry.ts = ts
    cx.updatedAt = ts
  end
end

local function scanCodexTrainer()
  if not GetNumTrainerServices or not GetTrainerServiceInfo then return end
  local npcId, _, nEntry = recordCodexNpcUnit("npc")
  if not npcId or not nEntry then
    npcId, _, nEntry = recordCodexNpcUnit("target")
  end
  if not nEntry then return end
  local cx = ensureCodexStore()
  local ts = (time and time()) or 0
  local num = math.min(300, tonumber(GetNumTrainerServices()) or 0)
  local updated = false
  for i = 1, num do
    local okS, sName, _, sType = pcall(GetTrainerServiceInfo, i)
    if okS and sType ~= "header" and type(sName) == "string" and sName ~= "" then
      local cost = 0
      if GetTrainerServiceCost then
        local okC, cVal = pcall(GetTrainerServiceCost, i)
        if okC and type(cVal) == "number" and cVal > 0 then cost = math.floor(cVal) end
      end
      local spellId = nil
      if GetTrainerServiceItemLink then
        local okLk, link = pcall(GetTrainerServiceItemLink, i)
        if okLk and type(link) == "string" then
          local sid = string.match(link, "spell:(%d+)") or string.match(link, "enchant:(%d+)")
          if sid then spellId = tonumber(sid) end
          local iid = parseItemIdFromLink(link)
          if iid then
            local _, full = recordCodexItem(iid)
            if not full then enqueueItemForBackscan(iid) end
          end
        end
      end
      if (not spellId or spellId <= 0) and GetSpellInfo then
        local okSp, _, _, _, _, _, _, sid = pcall(GetSpellInfo, sName)
        if okSp and type(sid) == "number" and sid > 0 then spellId = sid end
      end
      if spellId and spellId > 0 then
        pcall(recordCodexSpellById, spellId)
        if type(nEntry.teaches) ~= "table" then nEntry.teaches = {} end
        local sk = tostring(spellId)
        if nEntry.teaches[sk] == nil or (cost > 0 and nEntry.teaches[sk] ~= cost) then
          nEntry.teaches[sk] = cost
          updated = true
        end
      end
    end
  end
  if updated then
    nEntry.ts = ts
    cx.updatedAt = ts
  end
end

local function scanCodexCraft()
  if not GetCraftDisplaySkillLine or not GetNumCrafts or not GetCraftInfo then return end
  local okP, profName = pcall(GetCraftDisplaySkillLine)
  if not okP or type(profName) ~= "string" or profName == "" then return end
  local cx = ensureCodexStore()
  local ts = (time and time()) or 0
  local num = math.min(400, tonumber(GetNumCrafts()) or 0)
  local updated = false
  for i = 1, num do
    local okI, cName, _, cType = pcall(GetCraftInfo, i)
    if okI and cType ~= "header" and type(cName) == "string" and cName ~= "" then
      local spellId = nil
      if GetCraftItemLink then
        local okLk, link = pcall(GetCraftItemLink, i)
        if okLk and type(link) == "string" then
          local sid = string.match(link, "enchant:(%d+)") or string.match(link, "spell:(%d+)")
          if sid then spellId = tonumber(sid) end
        end
      end
      if (not spellId or spellId <= 0) and GetSpellInfo then
        local okSp, _, _, _, _, _, _, sid = pcall(GetSpellInfo, cName)
        if okSp and type(sid) == "number" and sid > 0 then spellId = sid end
      end
      if spellId and spellId > 0 then
        pcall(recordCodexSpellById, spellId)
        local reagents = {}
        local nReag = (GetCraftNumReagents and tonumber(GetCraftNumReagents(i))) or 0
        for ri = 1, math.min(nReag, 8) do
          local rLink = GetCraftReagentItemLink and GetCraftReagentItemLink(i, ri)
          local rId = rLink and parseItemIdFromLink(rLink) or nil
          if rId and rId > 0 then
            local _, rFull = recordCodexItem(rId)
            if not rFull then enqueueItemForBackscan(rId) end
            local _, _, rCount = GetCraftReagentInfo(i, ri)
            reagents[tostring(rId)] = math.max(1, math.floor(tonumber(rCount) or 1))
          end
        end
        local rk = tostring(spellId)
        local wasNew = (cx.recipes[rk] == nil)
        cx.recipes[rk] = {
          spellId = spellId,
          name = cName,
          prof = profName,
          outId = 0,
          outCount = 1,
          reagents = reagents,
          ts = ts,
        }
        trimCodexMap(cx.recipes, MAX_CODEX_RECIPES, wasNew)
        updated = true
      end
    end
  end
  if updated then cx.updatedAt = ts end
end

local function scanCodexGossipQuests()
  local npcId, _, nEntry = recordCodexNpcUnit("npc")
  if not npcId or not nEntry then return end
  local cx = ensureCodexStore()
  local ts = (time and time()) or 0
  local updated = false
  local function linkQuest(qid, isEnd)
    if type(qid) ~= "number" or qid <= 0 then return end
    enqueueQuestForBackscan(qid)
    local field = isEnd and "endsQuests" or "startsQuests"
    if type(nEntry[field]) ~= "table" then nEntry[field] = {} end
    local qk = tostring(qid)
    if not nEntry[field][qk] then
      nEntry[field][qk] = 1
      updated = true
    end
  end
  if C_GossipInfo then
    if C_GossipInfo.GetAvailableQuests then
      local okA, avail = pcall(C_GossipInfo.GetAvailableQuests)
      if okA and type(avail) == "table" then
        for _, q in ipairs(avail) do
          if type(q) == "table" and q.questID then linkQuest(q.questID, false) end
        end
      end
    end
    if C_GossipInfo.GetActiveQuests then
      local okAc, act = pcall(C_GossipInfo.GetActiveQuests)
      if okAc and type(act) == "table" then
        for _, q in ipairs(act) do
          if type(q) == "table" and q.questID then linkQuest(q.questID, true) end
        end
      end
    end
  end
  if updated then
    nEntry.ts = ts
    cx.updatedAt = ts
  end
end

local function harvestChatHyperlinks(msg)
  if type(msg) ~= "string" or not string.find(msg, "|H", 1, true) then return end
  for iidStr in string.gmatch(msg, "|Hitem:(%d+)") do
    local iid = tonumber(iidStr)
    if iid and iid > 0 and not seenChatLinks["i:" .. iidStr] then
      seenChatLinks["i:" .. iidStr] = true
      enqueueItemForBackscan(iid)
    end
  end
  for sidStr in string.gmatch(msg, "|Hspell:(%d+)") do
    local sid = tonumber(sidStr)
    if sid and sid > 0 and not seenChatLinks["s:" .. sidStr] then
      seenChatLinks["s:" .. sidStr] = true
      pcall(recordCodexSpellById, sid)
    end
  end
  for eidStr in string.gmatch(msg, "|Henchant:(%d+)") do
    local eid = tonumber(eidStr)
    if eid and eid > 0 and not seenChatLinks["s:" .. eidStr] then
      seenChatLinks["s:" .. eidStr] = true
      pcall(recordCodexSpellById, eid)
    end
  end
  for qidStr in string.gmatch(msg, "|Hquest:(%d+)") do
    local qid = tonumber(qidStr)
    if qid and qid > 0 and not seenChatLinks["q:" .. qidStr] then
      seenChatLinks["q:" .. qidStr] = true
      enqueueQuestForBackscan(qid)
    end
  end
end

local function scanCombatLogKnowledgeGraph()
  if isRestrictedApiClient() or not CombatLogGetCurrentEventInfo then return end
  local _, subevent, _, srcGuid, srcName, _, _, dstGuid, dstName, _, _, spellId = CombatLogGetCurrentEventInfo()
  if subevent == "SPELL_CAST_SUCCESS" or subevent == "SPELL_AURA_APPLIED" or subevent == "SPELL_DAMAGE" then
    local npcId = parseNpcIdFromGuid(srcGuid)
    if not npcId or type(spellId) ~= "number" or spellId <= 0 then return end
    local cacheKey = tostring(npcId) .. ":" .. tostring(spellId)
    if seenCombatNpcSpells[cacheKey] then return end
    seenCombatNpcSpells[cacheKey] = true
    local cx = ensureCodexStore()
    local nk = tostring(npcId)
    local nEntry = cx.npcs[nk]
    local wasNew = (nEntry == nil)
    if not nEntry then
      local curZone = getPlayerMapCoords()
      nEntry = { id = npcId, name = type(srcName) == "string" and srcName or ("NPC #" .. nk), zone = curZone or "" }
    end
    if type(nEntry.casts) ~= "table" then nEntry.casts = {} end
    nEntry.casts[tostring(spellId)] = 1
    nEntry.ts = (time and time()) or 0
    cx.npcs[nk] = nEntry
    trimCodexMap(cx.npcs, MAX_CODEX_NPCS, wasNew)
    pcall(recordCodexSpellById, spellId)
  elseif subevent == "UNIT_DIED" then
    local npcId = parseNpcIdFromGuid(dstGuid)
    if not npcId then return end
    local cacheKey = "died:" .. tostring(npcId)
    if seenCombatNpcSpells[cacheKey] then return end
    seenCombatNpcSpells[cacheKey] = true
    local cx = ensureCodexStore()
    local nk = tostring(npcId)
    local curZone, _, px, py = getPlayerMapCoords()
    local nEntry = cx.npcs[nk]
    local wasNew = (nEntry == nil)
    if not nEntry then
      nEntry = { id = npcId, name = type(dstName) == "string" and dstName or ("NPC #" .. nk), zone = curZone or "" }
    end
    if curZone and curZone ~= "" and px and py then
      recordSpawnPin(nEntry, curZone, px, py)
    end
    nEntry.ts = (time and time()) or 0
    cx.npcs[nk] = nEntry
    trimCodexMap(cx.npcs, MAX_CODEX_NPCS, wasNew)
  end
end

local function recordCodexWorldObjectUnit(unit)
  if not UnitGUID or not UnitExists then return nil end
  if isRestrictedApiClient() and (isPlayerInCombat() or isInRestrictedInstance()) then return nil end
  local okE, exists = pcall(UnitExists, unit)
  if not okE or isSecretValue(exists) or not exists then return nil end
  local okG, guid = pcall(UnitGUID, unit)
  if not okG or not isSafeString(guid) then return nil end
  local oid = parseObjectIdFromGuid(guid)
  if not oid then return nil end
  local cx = ensureCodexStore()
  local oKey = tostring(oid)
  local oWasNew = (cx.objects[oKey] == nil)
  local oEntry = cx.objects[oKey] or { id = oid, name = "", opens = 0, drops = {}, ts = (time and time()) or 0 }
  local okN, uName = UnitName and pcall(UnitName, unit) or false, nil
  if okN and isSafeString(uName) and uName ~= "" and uName ~= "Unknown" then
    oEntry.name = uName
  elseif (not oEntry.name or oEntry.name == "") and lastHoveredWorldObjectName then
    oEntry.name = lastHoveredWorldObjectName
  end
  local curZone, _, px, py = getPlayerMapCoords()
  if type(curZone) == "string" and curZone ~= "" then
    oEntry.zone = curZone
    recordSpawnPin(oEntry, curZone, px, py)
  end
  oEntry.ts = (time and time()) or 0
  cx.objects[oKey] = oEntry
  trimCodexMap(cx.objects, MAX_CODEX_OBJECTS, oWasNew)
  return oid, oEntry.name
end

local function resolveQuestSourceEntity()
  for _, unit in ipairs({ "questnpc", "npc", "target" }) do
    local nid = recordCodexNpcUnit(unit)
    if nid then
      local nName = (UnitName and UnitName(unit)) or ""
      return "npc", nid, (type(nName) == "string" and nName) or ""
    end
    local oid, oName = recordCodexWorldObjectUnit(unit)
    if oid then
      return "object", oid, (type(oName) == "string" and oName) or ""
    end
  end
  return nil, nil, ""
end

local function scanCodexOpenQuest(isCompleteStage)
  if not GetQuestID then return end
  local okQ, qid = pcall(GetQuestID)
  if not okQ or type(qid) ~= "number" or qid <= 0 then return end
  local title = (GetTitleText and GetTitleText()) or ""
  if type(title) ~= "string" or title == "" then return end

  local cx = ensureCodexStore()
  local key = tostring(qid)
  local qEntry = cx.quests[key] or { id = qid }
  qEntry.name = title

  local curZone, _, px, py = getPlayerMapCoords()
  if type(curZone) == "string" and curZone ~= "" and (not qEntry.zone or qEntry.zone == "") then
    qEntry.zone = curZone
  end
  local srcKind, srcId, srcName = resolveQuestSourceEntity()
  if isCompleteStage then
    if srcKind == "npc" and srcId then
      qEntry.endNpcId = srcId
      if srcName ~= "" then qEntry.endNpc = srcName end
    elseif srcKind == "object" and srcId then
      qEntry.endObjectId = srcId
    end
  else
    if srcKind == "npc" and srcId then
      qEntry.startNpcId = srcId
      if srcName ~= "" then qEntry.startNpc = srcName end
    elseif srcKind == "object" and srcId then
      qEntry.startObjectId = srcId
    end
    if px and py then
      qEntry.x = math.floor(px * 10 + 0.5) / 10
      qEntry.y = math.floor(py * 10 + 0.5) / 10
    end
  end

  local objTxt = GetObjectiveText and GetObjectiveText()
  if type(objTxt) == "string" and objTxt ~= "" then
    qEntry.obj = string.sub(objTxt, 1, 500)
  end
  local descTxt = GetQuestText and GetQuestText()
  if type(descTxt) == "string" and descTxt ~= "" and (not qEntry.desc or qEntry.desc == "") then
    qEntry.desc = string.sub(descTxt, 1, 650)
  end
  local money = GetRewardMoney and tonumber(GetRewardMoney())
  if money and money > 0 then qEntry.money = money end
  local xp = GetRewardXP and tonumber(GetRewardXP())
  if xp and xp > 0 then qEntry.xp = xp end

  if GetNumQuestRewards and GetQuestItemLink then
    local nRew = math.min(8, tonumber(GetNumQuestRewards()) or 0)
    if nRew > 0 then
      local rList = {}
      for i = 1, nRew do
        local link = GetQuestItemLink("reward", i)
        local iid, full = recordCodexItem(link)
        if iid then
          rList[#rList + 1] = iid
          if not full then enqueueItemForBackscan(iid) end
        end
      end
      if #rList > 0 then qEntry.rewards = rList end
    end
  end
  if GetNumQuestChoices and GetQuestItemLink then
    local nCh = math.min(8, tonumber(GetNumQuestChoices()) or 0)
    if nCh > 0 then
      local cList = {}
      for i = 1, nCh do
        local link = GetQuestItemLink("choice", i)
        local iid, full = recordCodexItem(link)
        if iid then
          cList[#cList + 1] = iid
          if not full then enqueueItemForBackscan(iid) end
        end
      end
      if #cList > 0 then qEntry.choices = cList end
    end
  end

  local qWasNew = (cx.quests[key] == nil)
  qEntry.ts = (time and time()) or 0
  cx.quests[key] = qEntry
  cx.updatedAt = qEntry.ts
  trimCodexMap(cx.quests, MAX_CODEX_QUESTS, qWasNew)
end

recordCodexSpellById = function(spellId, className, rankHint)
  if not isSafeNumber(spellId) or spellId <= 0 then return end
  local cx = ensureCodexStore()
  local key = tostring(spellId)
  local existing = cx.spells[key]
  if existing and type(existing.lines) == "table" and #existing.lines > 0 and type(existing.icon) == "string" and existing.icon ~= "" then
    return
  end

  local name, rank, icon = nil, nil, nil
  if C_Spell and C_Spell.GetSpellInfo then
    local okS, info = pcall(C_Spell.GetSpellInfo, spellId)
    if okS and not isSecretValue(info) and type(info) == "table" then
      name = isSafeString(info.name) and info.name or nil
      icon = (isSafeNumber(info.iconID) or isSafeString(info.iconID)) and info.iconID or nil
    end
  elseif GetSpellInfo then
    local okS, n, r, ic = pcall(GetSpellInfo, spellId)
    if okS then
      name = isSafeString(n) and n or nil
      rank = isSafeString(r) and r or nil
      icon = (isSafeNumber(ic) or isSafeString(ic)) and ic or nil
    end
  end
  if (not icon or tostring(icon) == "") and GetSpellTexture then
    local okT, tex = pcall(GetSpellTexture, spellId)
    if okT and (isSafeNumber(tex) or isSafeString(tex)) then icon = tex end
  end
  if not isSafeString(name) or name == "" then return end

  local lines, costTxt, rangeTxt, castTxt, cdTxt = {}, "", "", "", ""
  if not isPlayerInCombat() then
    if C_TooltipInfo and C_TooltipInfo.GetSpellByID then
      local okTt, ttData = pcall(C_TooltipInfo.GetSpellByID, spellId)
      if okTt and not isSecretValue(ttData) and type(ttData) == "table" and type(ttData.lines) == "table" then
        for i = 2, math.min(14, #ttData.lines) do
          local entry = ttData.lines[i]
          if not isSecretValue(entry) and type(entry) == "table" then
            local cl = stripColorCodes(entry.leftText)
            local cr = stripColorCodes(entry.rightText)
            if i <= 4 then
              if string.find(cl, "Mana") or string.find(cl, "Rage") or string.find(cl, "Energy") then costTxt = cl end
              if string.find(cr, "yd") or string.find(cl, "yd range") then rangeTxt = (cr ~= "" and cr or cl) end
              if string.find(cl, "cast") or cl == "Instant" or cl == "Instant cast" or cl == "Channeled" then castTxt = cl end
              if string.find(cr, "cooldown") or string.find(cl, "cooldown") then cdTxt = (cr ~= "" and cr or cl) end
            end
            if cl ~= "" then
              lines[#lines + 1] = (cr ~= "") and (cl .. "   " .. cr) or cl
            end
          end
        end
      end
    else
      local tip = getCodexScanTooltip()
      if tip and tip.SetSpellByID then
        pcall(function()
          tip:SetOwner(WorldFrame, "ANCHOR_NONE")
          tip:ClearLines()
          tip:SetSpellByID(spellId)
          local num = math.min(14, tonumber(tip:NumLines()) or 0)
          for i = 2, num do
            local lf = _G["LiteForgeCodexScanTipTextLeft" .. tostring(i)]
            local rf = _G["LiteForgeCodexScanTipTextRight" .. tostring(i)]
            local cl = stripColorCodes(lf and lf.GetText and lf:GetText())
            local cr = stripColorCodes(rf and rf.IsShown and rf:IsShown() and rf.GetText and rf:GetText())
            if i <= 4 then
              if string.find(cl, "Mana") or string.find(cl, "Rage") or string.find(cl, "Energy") then costTxt = cl end
              if string.find(cr, "yd") or string.find(cl, "yd range") then rangeTxt = (cr ~= "" and cr or cl) end
              if string.find(cl, "cast") or cl == "Instant" or cl == "Instant cast" or cl == "Channeled" then castTxt = cl end
              if string.find(cr, "cooldown") or string.find(cl, "cooldown") then cdTxt = (cr ~= "" and cr or cl) end
            end
            if cl ~= "" then
              lines[#lines + 1] = (cr ~= "") and (cl .. "   " .. cr) or cl
            end
          end
        end)
      end
    end
  end

  local sWasNew = (existing == nil)
  cx.spells[key] = {
    id = spellId,
    name = name,
    rank = tostring((rank and rank ~= "" and rank) or rankHint or ""),
    icon = icon and tostring(icon) or "",
    cls = tostring(className or ""),
    cost = costTxt,
    range = rangeTxt,
    cast = castTxt,
    cd = cdTxt,
    lines = (#lines > 0) and lines or (existing and existing.lines) or nil,
    ts = (time and time()) or 0,
  }
  cx.updatedAt = (time and time()) or 0
  trimCodexMap(cx.spells, MAX_CODEX_SPELLS, sWasNew)
end

local function scanCodexPassivePlayerState()
  if not LFC.isModuleActive("codex") or isPlayerInCombat() then return end
  local now = (GetTime and GetTime()) or 0
  if (now - lastPassiveSweepAt) < 12.0 then return end
  lastPassiveSweepAt = now

  pcall(scanCurrentZoneMapArt)

  -- 0. Sweep visible nameplates only on legacy Classic clients (restricted frame API on Forever/Midnight)
  if not isRestrictedApiClient() and C_NamePlate and C_NamePlate.GetNamePlates then
    local okNp, plates = pcall(C_NamePlate.GetNamePlates)
    if okNp and type(plates) == "table" then
      for i = 1, math.min(#plates, 80) do
        local plate = plates[i]
        local unit = plate and plate.namePlateUnitToken
        if type(unit) == "string" and unit ~= "" then
          pcall(recordCodexNpcUnit, unit)
        end
      end
    end
  end

  -- 1. Equipped items, bags & bank (queues any uncached items seamlessly)
  local itemBudget = 48
  local cx = ensureCodexStore()
  if GetInventoryItemLink then
    for slot = 1, 19 do
      local okL, link = pcall(GetInventoryItemLink, "player", slot)
      local iid = okL and parseItemIdFromLink(link)
      if iid and not isItemFullyCataloged(cx.items[tostring(iid)]) then
        if itemBudget > 0 then
          local _, full = recordCodexItem(link)
          itemBudget = itemBudget - 1
          if not full then enqueueItemForBackscan(iid) end
        else
          enqueueItemForBackscan(iid)
        end
      end
    end
  end
  local getNumSlots = (C_Container and C_Container.GetContainerNumSlots) or GetContainerNumSlots
  local getBagLink = (C_Container and C_Container.GetContainerItemLink) or GetContainerItemLink
  if getNumSlots and getBagLink then
    for bag = 0, 11 do
      local okN, nSlots = pcall(getNumSlots, bag)
      for slot = 1, (okN and tonumber(nSlots) or 0) do
        local okL, link = pcall(getBagLink, bag, slot)
        local iid = okL and parseItemIdFromLink(link)
        if iid and not isItemFullyCataloged(cx.items[tostring(iid)]) then
          if itemBudget > 0 then
            local _, full = recordCodexItem(link)
            itemBudget = itemBudget - 1
            if not full then enqueueItemForBackscan(iid) end
          else
            enqueueItemForBackscan(iid)
          end
        end
      end
    end
  end

  -- 2. Active Quest Log metadata (captures quest IDs, levels, zone headers & objectives)
  if GetNumQuestLogEntries and GetQuestLogTitle then
    local okQ, numEntries = pcall(GetNumQuestLogEntries)
    local currentHeaderZone = ""
    for i = 1, (okQ and tonumber(numEntries) or 0) do
      local okT, title, level, _, isHeader, _, _, _, questID = pcall(GetQuestLogTitle, i)
      if okT and type(title) == "string" and title ~= "" then
        if isHeader then
          currentHeaderZone = title
        elseif type(questID) == "number" and questID > 0 then
          local qk = tostring(questID)
          local qEntry = cx.quests[qk] or { id = questID }
          qEntry.name = title
          if type(level) == "number" and level > 0 then qEntry.qlvl = level end
          if currentHeaderZone ~= "" and (not qEntry.zone or qEntry.zone == "") then
            qEntry.zone = currentHeaderZone
          end
          if (not qEntry.obj or qEntry.obj == "") and GetQuestLogLeaderBoard then
            local okL, nObj = pcall(GetNumQuestLeaderBoards, i)
            if okL and type(nObj) == "number" and nObj > 0 then
              local oParts = {}
              for oi = 1, math.min(6, nObj) do
                local okDesc, desc = pcall(GetQuestLogLeaderBoard, oi, i)
                if okDesc and type(desc) == "string" and desc ~= "" then
                  oParts[#oParts + 1] = stripColorCodes(desc)
                end
              end
              if #oParts > 0 then
                qEntry.obj = string.sub(table.concat(oParts, " • "), 1, 500)
              end
            end
          end
          local qWasNew = (cx.quests[qk] == nil)
          qEntry.ts = (time and time()) or 0
          cx.quests[qk] = qEntry
          trimCodexMap(cx.quests, MAX_CODEX_QUESTS, qWasNew)
        end
      end
    end
  elseif C_QuestLog and C_QuestLog.GetNumQuestLogEntries and C_QuestLog.GetInfo then
    local okQ, numEntries = pcall(C_QuestLog.GetNumQuestLogEntries)
    local currentHeaderZone = ""
    for i = 1, (okQ and tonumber(numEntries) or 0) do
      local okI, info = pcall(C_QuestLog.GetInfo, i)
      if okI and type(info) == "table" and type(info.title) == "string" and info.title ~= "" then
        if info.isHeader then
          currentHeaderZone = info.title
        elseif type(info.questID) == "number" and info.questID > 0 then
          local qk = tostring(info.questID)
          local qWasNew = (cx.quests[qk] == nil)
          local qEntry = cx.quests[qk] or { id = info.questID }
          qEntry.name = info.title
          if type(info.level) == "number" and info.level > 0 then qEntry.qlvl = info.level end
          if currentHeaderZone ~= "" and (not qEntry.zone or qEntry.zone == "") then
            qEntry.zone = currentHeaderZone
          end
          qEntry.ts = (time and time()) or 0
          cx.quests[qk] = qEntry
          trimCodexMap(cx.quests, MAX_CODEX_QUESTS, qWasNew)
        end
      end
    end
  end

  -- 3. Known Player Spellbook spells (supports both modern C_SpellBook and Classic GetNumSpellTabs)
  if C_SpellBook and C_SpellBook.GetNumSpellBookSkillLines and C_SpellBook.GetSpellBookSkillLineInfo and C_SpellBook.GetSpellBookItemInfo then
    local playerClass = (UnitClass and UnitClass("player")) or ""
    local spellBudget = 36
    local okLines, numLines = pcall(C_SpellBook.GetNumSpellBookSkillLines)
    local bank = (Enum and Enum.SpellBookSpellBank and Enum.SpellBookSpellBank.Player) or 0
    for t = 1, math.min(8, okLines and tonumber(numLines) or 0) do
      if spellBudget <= 0 then break end
      local okInfo, lineInfo = pcall(C_SpellBook.GetSpellBookSkillLineInfo, t)
      if okInfo and type(lineInfo) == "table" then
        local offset = tonumber(lineInfo.itemIndexOffset) or 0
        local count = tonumber(lineInfo.numSpellBookItems) or 0
        for s = offset + 1, offset + count do
          if spellBudget <= 0 then break end
          local okI, itemInfo = pcall(C_SpellBook.GetSpellBookItemInfo, s, bank)
          if okI and type(itemInfo) == "table" and tonumber(itemInfo.spellID) and tonumber(itemInfo.spellID) > 0 then
            local spellId = math.floor(tonumber(itemInfo.spellID))
            if not cx.spells[tostring(spellId)] then
              recordCodexSpellById(spellId, playerClass, itemInfo.subName)
              spellBudget = spellBudget - 1
            end
          end
        end
      end
    end
  elseif GetNumSpellTabs and GetSpellTabInfo and GetSpellBookItemInfo then
    local playerClass = (UnitClass and UnitClass("player")) or ""
    local spellBudget = 36
    local okTabs, numTabs = pcall(GetNumSpellTabs)
    for t = 1, math.min(6, okTabs and tonumber(numTabs) or 0) do
      if spellBudget <= 0 then break end
      local okTab, _, _, offset, numSpells = pcall(GetSpellTabInfo, t)
      if okTab and type(offset) == "number" and type(numSpells) == "number" then
        for s = offset + 1, offset + numSpells do
          if spellBudget <= 0 then break end
          local okI, skillType, spellId = pcall(GetSpellBookItemInfo, s, "spell")
          if okI and skillType == "SPELL" and type(spellId) == "number" and spellId > 0 then
            if not cx.spells[tostring(spellId)] then
              local rankHint = (GetSpellSubtext and GetSpellSubtext(spellId)) or nil
              recordCodexSpellById(spellId, playerClass, rankHint)
              spellBudget = spellBudget - 1
            end
          end
        end
      end
    end
  end

  -- 4. One-time per session harvest of completed quests & local Auctionator/Market databases
  if not ahDatabaseHarvested then
    ahDatabaseHarvested = true
    pcall(harvestCharacterCompletedQuests)
    pcall(harvestAuctionHouseDatabases)
    -- Second pass 12s later in case Auctionator initializes its in-memory Database.db lazily
    if C_Timer and C_Timer.After then
      C_Timer.After(12.0, function()
        if LFC.isModuleActive("codex") then
          pcall(harvestAuctionHouseDatabases)
        end
      end)
    end
  end
end

local function scheduleCodexPassiveSweep(delay)
  if passiveSweepPending or not (C_Timer and C_Timer.After) then return end
  passiveSweepPending = true
  C_Timer.After(delay or 3.5, function()
    passiveSweepPending = false
    pcall(scanCodexPassivePlayerState)
  end)
end

local function triggerManualBackscanAndReport()
  lastPassiveSweepAt = 0
  pcall(scanCodexPassivePlayerState)
  local totalCompleted, qQueued = harvestCharacterCompletedQuests()
  local ahQueued = harvestAuctionHouseDatabases()
  ensureBackscanTicker()

  local cx = ensureCodexStore()
  local nItems = countTableKeys(cx.items)
  local nQuests = countTableKeys(cx.quests)
  local nNpcs = countTableKeys(cx.npcs)
  local nObjects = countTableKeys(cx.objects)
  local nSpells = countTableKeys(cx.spells)
  local nRecipes = countTableKeys(cx.recipes)
  local remItems = math.max(0, #pendingItemQueue - itemQueueHead + 1)
  local remQuests = math.max(0, #pendingQuestQueue - questQueueHead + 1)
  local _ = qQueued
  local _ = ahQueued

  print(string.format(
    "|cFFD4A853LiteForge Codex (%s):|r %d items, %d quests (%d completed on char), %d NPCs, %d objects, %d spells, %d recipes saved locally.",
    tostring(cx.flavor or "forever"),
    nItems,
    nQuests,
    totalCompleted or 0,
    nNpcs,
    nObjects,
    nSpells,
    nRecipes
  ))
  if remItems > 0 or remQuests > 0 then
    print(string.format(
      "|cFFD4A853LiteForge Codex:|r Back-scanning %d AH/market items & %d completed quests in background out of combat (/reload when done to flush to disk).",
      remItems,
      remQuests
    ))
  end
end

-- Hook item tooltip hover passively using Blizzard's modern non-tainting TooltipDataProcessor
-- on WoW Forever (1.60.x) & Retail (10.0+/12.0+), falling back to GameTooltip:HookScript only on legacy clients.
if TooltipDataProcessor and TooltipDataProcessor.AddTooltipPostCall and Enum and Enum.TooltipDataType and Enum.TooltipDataType.Item then
  pcall(function()
    TooltipDataProcessor.AddTooltipPostCall(Enum.TooltipDataType.Item, function(_, data)
      if not LFC.isModuleActive("codex") or isPlayerInCombat() then return end
      if isSecretValue(data) or type(data) ~= "table" then return end
      local iid = data.id
      if isSafeNumber(iid) and iid > 0 and iid ~= lastHoveredItemLink then
        lastHoveredItemLink = iid
        pcall(recordCodexItem, iid)
      end
    end)
  end)
elseif not isRestrictedApiClient() and GameTooltip and GameTooltip.HookScript then
  if GameTooltip.GetItem then
    pcall(function()
      GameTooltip:HookScript("OnTooltipSetItem", function(tip)
        if not LFC.isModuleActive("codex") or isPlayerInCombat() then return end
        local _, link = tip:GetItem()
        if isSafeString(link) and link ~= lastHoveredItemLink then
          lastHoveredItemLink = link
          pcall(recordCodexItem, link)
        end
      end)
    end)
  end
  pcall(function()
    GameTooltip:HookScript("OnShow", function()
      if not LFC.isModuleActive("codex") or isPlayerInCombat() then return end
      if UnitExists and UnitExists("mouseover") then return end
      local l1 = _G["GameTooltipTextLeft1"]
      local txt = stripColorCodes(l1 and l1.GetText and l1:GetText())
      if #txt >= 3 and #txt <= 64 then
        lastHoveredWorldObjectName = txt
        lastHoveredWorldObjectAt = (GetTime and GetTime()) or 0
      end
    end)
  end)
end

LFC.registerModule("codex", {
  sweep = scanCodexPassivePlayerState,
  scanAndReport = triggerManualBackscanAndReport,
  onEnable = function() scheduleCodexPassiveSweep(1.0) end,
})

local codexFrame = CreateFrame("Frame")
local safeEvents = {
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "ZONE_CHANGED_NEW_AREA",
  "BAG_UPDATE_DELAYED",
  "BANKFRAME_OPENED",
  "MERCHANT_SHOW",
  "MERCHANT_UPDATE",
  "LOOT_READY",
  "LOOT_OPENED",
  "QUEST_DETAIL",
  "QUEST_PROGRESS",
  "QUEST_COMPLETE",
  "QUEST_ACCEPTED",
  "QUEST_TURNED_IN",
  "QUEST_GREETING",
  "GOSSIP_SHOW",
  "TRAINER_SHOW",
  "TRAINER_UPDATE",
  "TAXIMAP_OPENED",
  "MAIL_SHOW",
  "MAIL_INBOX_UPDATE",
  "GUILDBANKBAGSLOTS_CHANGED",
  "PLAYER_TARGET_CHANGED",
  "UPDATE_MOUSEOVER_UNIT",
  "AUCTION_HOUSE_SHOW",
  "AUCTION_HOUSE_CLOSED",
  "AUCTION_ITEM_LIST_UPDATE",
  "REPLICATE_ITEM_LIST_UPDATE",
  "AUCTION_HOUSE_BROWSE_RESULTS_UPDATED",
  "AUCTION_HOUSE_BROWSE_RESULTS_ADDED",
  "ITEM_DATA_LOAD_RESULT",
  "QUEST_DATA_LOAD_RESULT",
  "TRADE_SKILL_SHOW",
  "TRADE_SKILL_UPDATE",
  "CRAFT_SHOW",
  "CRAFT_UPDATE",
  "UNIT_SPELLCAST_SENT",
  "QUEST_LOG_UPDATE",
  "INSPECT_READY",
  "START_LOOT_ROLL",
}
for _, ev in ipairs(safeEvents) do
  pcall(function() codexFrame:RegisterEvent(ev) end)
end

-- Legacy Classic Era / TBC / MoP only: WoW Forever (1.60.x) & Retail Midnight (12.0+)
-- explicitly forbid COMBAT_LOG_EVENT_UNFILTERED and restrict nameplate/chat/encounter payloads.
if not isRestrictedApiClient() then
  for _, ev in ipairs({
    "NAME_PLATE_UNIT_ADDED",
    "ENCOUNTER_LOOT_RECEIVED",
    "COMBAT_LOG_EVENT_UNFILTERED",
    "CHAT_MSG_LOOT",
    "CHAT_MSG_SYSTEM",
    "CHAT_MSG_PARTY",
    "CHAT_MSG_PARTY_LEADER",
    "CHAT_MSG_RAID",
    "CHAT_MSG_RAID_LEADER",
    "CHAT_MSG_GUILD",
    "CHAT_MSG_CHANNEL",
    "CHAT_MSG_SAY",
    "CHAT_MSG_YELL",
    "CHAT_MSG_WHISPER",
  }) do
    pcall(function() codexFrame:RegisterEvent(ev) end)
  end
end

codexFrame:SetScript("OnEvent", function(_, event, arg1, arg2, arg3)
  if not LFC.isModuleActive("codex") then return end
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    refreshCachedClientMeta()
    scheduleCodexPassiveSweep(3.5)
  elseif event == "ZONE_CHANGED_NEW_AREA" then
    pcall(scanCurrentZoneMapArt)
    if not isRestrictedApiClient() and C_NamePlate and C_NamePlate.GetNamePlates then
      local okNp, plates = pcall(C_NamePlate.GetNamePlates)
      if okNp and type(plates) == "table" then
        for i = 1, math.min(#plates, 80) do
          local plate = plates[i]
          local unit = plate and plate.namePlateUnitToken
          if type(unit) == "string" and unit ~= "" then
            pcall(recordCodexNpcUnit, unit)
          end
        end
      end
    end
  elseif event == "BAG_UPDATE_DELAYED" or event == "BANKFRAME_OPENED" then
    if event == "BANKFRAME_OPENED" then
      pcall(recordCodexNpcUnit, "npc")
    end
    scheduleCodexPassiveSweep(3.0)
  elseif event == "GOSSIP_SHOW" or event == "QUEST_GREETING" then
    pcall(scanCodexGossipQuests)
  elseif event == "TRAINER_SHOW" or event == "TRAINER_UPDATE" then
    pcall(scanCodexTrainer)
  elseif event == "CRAFT_SHOW" or event == "CRAFT_UPDATE" then
    pcall(scanCodexCraft)
  elseif event == "TAXIMAP_OPENED" or event == "MAIL_SHOW" then
    pcall(recordCodexNpcUnit, "npc")
  elseif event == "MAIL_INBOX_UPDATE" then
    local nowT = (GetTime and GetTime()) or 0
    if not isPlayerInCombat() and (nowT - lastMailScanAt) >= 3.0 and GetInboxNumItems and GetInboxItemLink then
      lastMailScanAt = nowT
      pcall(function()
        local num = math.min(50, tonumber(GetInboxNumItems()) or 0)
        for mi = 1, num do
          for ai = 1, 12 do
            local link = GetInboxItemLink(mi, ai)
            if link then
              local iid, full = recordCodexItem(link)
              if iid and not full then enqueueItemForBackscan(iid) end
            end
          end
        end
      end)
    end
  elseif event == "GUILDBANKBAGSLOTS_CHANGED" then
    local nowT = (GetTime and GetTime()) or 0
    if not isPlayerInCombat() and (nowT - lastGuildBankScanAt) >= 4.0 and GetCurrentGuildBankTab and GetGuildBankItemLink then
      lastGuildBankScanAt = nowT
      pcall(function()
        local tab = GetCurrentGuildBankTab()
        if type(tab) == "number" and tab > 0 then
          for sl = 1, 98 do
            local link = GetGuildBankItemLink(tab, sl)
            if link then
              local iid, full = recordCodexItem(link)
              if iid and not full then enqueueItemForBackscan(iid) end
            end
          end
        end
      end)
    end
  elseif event == "START_LOOT_ROLL" then
    if GetLootRollItemLink and arg1 then
      local okL, link = pcall(GetLootRollItemLink, arg1)
      if okL and link then
        local iid, full = recordCodexItem(link)
        if iid and not full then enqueueItemForBackscan(iid) end
      end
    end
  elseif event == "ENCOUNTER_LOOT_RECEIVED" then
    local iid = parseItemIdFromLink(arg3) or (type(arg2) == "number" and arg2 or nil)
    if iid and iid > 0 then
      local _, full = recordCodexItem(iid)
      if not full then enqueueItemForBackscan(iid) end
    end
  elseif event == "COMBAT_LOG_EVENT_UNFILTERED" then
    pcall(scanCombatLogKnowledgeGraph)
  elseif type(event) == "string" and string.sub(event, 1, 9) == "CHAT_MSG_" then
    if type(arg1) == "string" then
      pcall(harvestChatHyperlinks, arg1)
    end
  elseif event == "MERCHANT_SHOW" or event == "MERCHANT_UPDATE" then
    pcall(scanCodexMerchant)
  elseif event == "LOOT_READY" or event == "LOOT_OPENED" then
    pcall(scanCodexLoot)
  elseif event == "TRADE_SKILL_SHOW" or event == "TRADE_SKILL_UPDATE" then
    pcall(scanCodexTradeSkill)
  elseif event == "UNIT_SPELLCAST_SENT" then
    -- Capture exact Herb / Mining / Chest / World Object gathering target + player coordinates out of combat!
    if isPlayerInCombat() or (isRestrictedApiClient() and isInRestrictedInstance()) then return end
    if isSafeString(arg1) and arg1 == "player" and isSafeString(arg2) then
      local objName = stripColorCodes(arg2)
      local sameAsTarget = false
      if UnitExists and UnitName then
        local okE, ex = pcall(UnitExists, "target")
        if okE and not isSecretValue(ex) and ex then
          local okN, tn = pcall(UnitName, "target")
          if okN and isSafeString(tn) and tn == objName then sameAsTarget = true end
        end
      end
      if #objName >= 3 and #objName <= 64 and not sameAsTarget then
        lastHoveredWorldObjectName = objName
        lastHoveredWorldObjectAt = (GetTime and GetTime()) or 0
        local curZone, _, px, py = getPlayerMapCoords()
        if type(curZone) == "string" and curZone ~= "" and px and py and px > 0 and py > 0 then
          local cx = ensureCodexStore()
          local okKey = "n:" .. string.lower(objName)
          local oEntry = cx.objects[okKey]
          local wasNew = (oEntry == nil)
          if not oEntry then
            oEntry = { id = 0, name = objName, zone = curZone, opens = 0 }
          end
          if not oEntry.zone or oEntry.zone == "" then oEntry.zone = curZone end
          recordSpawnPin(oEntry, curZone, px, py)
          oEntry.ts = (time and time()) or 0
          cx.objects[okKey] = oEntry
          cx.updatedAt = oEntry.ts
          trimCodexMap(cx.objects, MAX_CODEX_OBJECTS, wasNew)
        end
      end
    end
  elseif event == "QUEST_LOG_UPDATE" then
    -- Passively index active quest log objectives (required items/NPCs) out of combat (throttled 5s)
    local nowT = (GetTime and GetTime()) or 0
    if not isPlayerInCombat() and (nowT - lastQuestLogScanAt) >= 5.0 then
      lastQuestLogScanAt = nowT
      pcall(function()
        local cx = ensureCodexStore()
        local curZone = getPlayerMapCoords()
        local ts = (time and time()) or 0
        if C_QuestLog and C_QuestLog.GetNumQuestLogEntries and C_QuestLog.GetInfo then
          local num = C_QuestLog.GetNumQuestLogEntries() or 0
          for i = 1, math.min(num, 60) do
            local info = C_QuestLog.GetInfo(i)
            if type(info) == "table" and not info.isHeader and info.questID and info.questID > 0 and info.title then
              local qk = tostring(info.questID)
              local qEntry = cx.quests[qk]
              local wasNew = (qEntry == nil)
              if not qEntry then qEntry = { id = info.questID } end
              if not qEntry.name or qEntry.name == "" then qEntry.name = info.title end
              if (not qEntry.lvl or qEntry.lvl == 0) and info.level and info.level > 0 then qEntry.lvl = info.level end
              if (not qEntry.zone or qEntry.zone == "") and type(curZone) == "string" and curZone ~= "" then qEntry.zone = curZone end
              if C_QuestLog.GetQuestObjectives then
                local okO, objs = pcall(C_QuestLog.GetQuestObjectives, info.questID)
                if okO and type(objs) == "table" and #objs > 0 then
                  local parts = {}
                  for _, o in ipairs(objs) do
                    if type(o) == "table" and type(o.text) == "string" and o.text ~= "" then
                      parts[#parts + 1] = stripColorCodes(o.text)
                    end
                  end
                  if #parts > 0 then qEntry.obj = table.concat(parts, "\n") end
                end
              end
              qEntry.ts = ts
              cx.quests[qk] = qEntry
              trimCodexMap(cx.quests, MAX_CODEX_QUESTS, wasNew)
            end
          end
        elseif GetNumQuestLogEntries and GetQuestLogTitle then
          local num = GetNumQuestLogEntries() or 0
          for i = 1, math.min(num, 60) do
            local title, lvl, _, isHeader, _, _, _, qid = GetQuestLogTitle(i)
            if not isHeader and type(qid) == "number" and qid > 0 and type(title) == "string" and title ~= "" then
              local qk = tostring(qid)
              local qEntry = cx.quests[qk]
              local wasNew = (qEntry == nil)
              if not qEntry then qEntry = { id = qid } end
              if not qEntry.name or qEntry.name == "" then qEntry.name = title end
              if (not qEntry.lvl or qEntry.lvl == 0) and type(lvl) == "number" and lvl > 0 then qEntry.lvl = lvl end
              if GetNumQuestLeaderBoards and GetQuestLogLeaderBoard then
                local nObj = GetNumQuestLeaderBoards(i) or 0
                if nObj > 0 then
                  local parts = {}
                  for oi = 1, math.min(nObj, 10) do
                    local desc = GetQuestLogLeaderBoard(oi, i)
                    if type(desc) == "string" and desc ~= "" then
                      parts[#parts + 1] = stripColorCodes(desc)
                    end
                  end
                  if #parts > 0 then qEntry.obj = table.concat(parts, "\n") end
                end
              end
              qEntry.ts = ts
              cx.quests[qk] = qEntry
              trimCodexMap(cx.quests, MAX_CODEX_QUESTS, wasNew)
            end
          end
        end
      end)
    end
  elseif event == "INSPECT_READY" then
    if not isPlayerInCombat() and not (isRestrictedApiClient() and isInRestrictedInstance()) and GetInventoryItemLink then
      pcall(function()
        local okE, ex = UnitExists and pcall(UnitExists, "target") or false, false
        local okP, isPl = (okE and not isSecretValue(ex) and ex and UnitIsPlayer) and pcall(UnitIsPlayer, "target") or false, false
        if not (okP and not isSecretValue(isPl) and isPl) then return end
        for slot = 1, 19 do
          local okL, link = pcall(GetInventoryItemLink, "target", slot)
          if okL and isSafeString(link) then pcall(recordCodexItem, link) end
        end
      end)
    end
  elseif event == "QUEST_DETAIL" then
    pcall(scanCodexOpenQuest, false)
  elseif event == "QUEST_PROGRESS" or event == "QUEST_COMPLETE" then
    pcall(scanCodexOpenQuest, true)
  elseif event == "QUEST_ACCEPTED" then
    local qid = (type(arg2) == "number" and arg2 > 0) and arg2 or ((type(arg1) == "number" and arg1 > 0) and arg1 or nil)
    if qid then
      local cx = ensureCodexStore()
      local qk = tostring(qid)
      local qEntry = cx.quests[qk] or { id = qid }
      local srcKind, srcId, srcName = resolveQuestSourceEntity()
      if srcKind == "npc" and srcId then
        qEntry.startNpcId = srcId
        if srcName ~= "" then qEntry.startNpc = srcName end
      elseif srcKind == "object" and srcId then
        qEntry.startObjectId = srcId
      end
      local curZone, _, px, py = getPlayerMapCoords()
      if type(curZone) == "string" and curZone ~= "" and (not qEntry.zone or qEntry.zone == "") then
        qEntry.zone = curZone
      end
      if px and py and (not qEntry.x or qEntry.x == 0) then
        qEntry.x = math.floor(px * 10 + 0.5) / 10
        qEntry.y = math.floor(py * 10 + 0.5) / 10
      end
      local qWasNew = (cx.quests[qk] == nil)
      qEntry.ts = (time and time()) or 0
      cx.quests[qk] = qEntry
      cx.updatedAt = qEntry.ts
      trimCodexMap(cx.quests, MAX_CODEX_QUESTS, qWasNew)
      enqueueQuestForBackscan(qid)
    end
  elseif event == "QUEST_TURNED_IN" then
    local qid = tonumber(arg1)
    if qid and qid > 0 then
      local cx = ensureCodexStore()
      local qk = tostring(qid)
      local qEntry = cx.quests[qk] or { id = qid }
      local srcKind, srcId, srcName = resolveQuestSourceEntity()
      if srcKind == "npc" and srcId then
        qEntry.endNpcId = srcId
        if srcName ~= "" then qEntry.endNpc = srcName end
      elseif srcKind == "object" and srcId then
        qEntry.endObjectId = srcId
      end
      local xpReward = tonumber(arg2)
      local moneyReward = tonumber(arg3)
      if xpReward and xpReward > 0 then qEntry.xp = math.floor(xpReward) end
      if moneyReward and moneyReward > 0 then qEntry.money = math.floor(moneyReward) end
      local qWasNew = (cx.quests[qk] == nil)
      qEntry.ts = (time and time()) or 0
      cx.quests[qk] = qEntry
      cx.updatedAt = qEntry.ts
      trimCodexMap(cx.quests, MAX_CODEX_QUESTS, qWasNew)
      enqueueQuestForBackscan(qid)
    end
    if C_Timer and C_Timer.After then
      C_Timer.After(2.0, function() pcall(harvestCharacterCompletedQuests) end)
    end
  elseif event == "AUCTION_HOUSE_SHOW" or event == "AUCTION_HOUSE_CLOSED" then
    pcall(recordCodexNpcUnit, "npc")
    pcall(harvestAuctionHouseDatabases)
  elseif event == "AUCTION_ITEM_LIST_UPDATE"
    or event == "REPLICATE_ITEM_LIST_UPDATE"
    or event == "AUCTION_HOUSE_BROWSE_RESULTS_UPDATED"
    or event == "AUCTION_HOUSE_BROWSE_RESULTS_ADDED"
  then
    pcall(scanLiveAuctionHouseListings)
  elseif event == "ITEM_DATA_LOAD_RESULT" then
    local itemId = tonumber(arg1)
    if itemId and itemId > 0 and arg2 and not isPlayerInCombat() then
      local cx = ensureCodexStore()
      if not isItemFullyCataloged(cx.items[tostring(itemId)]) then
        local _, full = recordCodexItem(itemId)
        if not full and (itemAttemptCount[itemId] or 0) < 3 then
          pendingItemRetries[itemId] = ((GetTime and GetTime()) or 0) + 1.5
          ensureBackscanTicker()
        end
      end
    end
  elseif event == "QUEST_DATA_LOAD_RESULT" then
    local qid = tonumber(arg1)
    if qid and qid > 0 and arg2 and not isPlayerInCombat() then
      local cx = ensureCodexStore()
      if not isQuestCataloged(cx.quests[tostring(qid)]) then
        local okQ = recordCompletedQuestById(qid)
        if not okQ and (questAttemptCount[qid] or 0) < 3 then
          pendingQuestRetries[qid] = ((GetTime and GetTime()) or 0) + 1.5
          ensureBackscanTicker()
        end
      end
    end
  elseif event == "PLAYER_TARGET_CHANGED" or event == "UPDATE_MOUSEOVER_UNIT" or event == "NAME_PLATE_UNIT_ADDED" then
    local now = (GetTime and GetTime()) or 0
    if event == "PLAYER_TARGET_CHANGED" then
      pcall(recordCodexNpcUnit, "target")
    elseif event == "NAME_PLATE_UNIT_ADDED" and type(arg1) == "string" then
      pcall(recordCodexNpcUnit, arg1)
    elseif (now - lastUnitScanAt) >= 0.35 then
      lastUnitScanAt = now
      pcall(recordCodexNpcUnit, "mouseover")
    end
  end
end)
