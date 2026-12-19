-- LiteForgeCompanion_Codex: Disableable child addon for passive out-of-combat Codex discovery.
local LFC = _G.LiteForgeCompanionCore
if not LFC then return end

local getClientTocVersion = LFC.getClientTocVersion
local isForeverClient = LFC.isForeverClient
local getPlayerMapCoords = LFC.getPlayerMapCoords

-- ============================================================================
-- 5. Passive Global Codex Collector (Items, Spells, Quests, NPCs, Objects & Drops)
--    Writes purely to local disk (`WTF/Account/.../SavedVariables/LiteForgeCompanion.lua`)
--    so players accumulate discoveries offline and catch up when LiteForge Desktop
--    syncs under a signed-in Battle.net account.
-- ============================================================================

local MAX_CODEX_ITEMS = 12000
local MAX_CODEX_NPCS = 8000
local MAX_CODEX_QUESTS = 5000
local MAX_CODEX_OBJECTS = 4000
local MAX_CODEX_SPELLS = 5000
local seenLootGuids = {}
local lastUnitScanAt = 0
local lastHoveredWorldObjectName = nil
local lastHoveredWorldObjectAt = 0
local passiveSweepPending = false
local lastPassiveSweepAt = 0
local codexScanTip = nil

local function detectClientFlavorTag()
  if isForeverClient() then return "forever" end
  local toc = getClientTocVersion()
  if toc >= 100000 then return "retail" end
  if toc >= 30000 then return "classic" end
  if toc >= 20000 then return "classic_anniversary" end
  return "classic_era"
end

local function ensureCodexStore()
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = { schemaVersion = 3, characters = {} }
  end
  if type(LiteForgeCompanionDB.codex) ~= "table" then
    LiteForgeCompanionDB.codex = {}
  end
  local cx = LiteForgeCompanionDB.codex
  cx.flavor = detectClientFlavorTag()
  cx.toc = getClientTocVersion()
  cx.realm = (GetRealmName and GetRealmName()) or cx.realm or ""
  if type(cx.items) ~= "table" then cx.items = {} end
  if type(cx.quests) ~= "table" then cx.quests = {} end
  if type(cx.npcs) ~= "table" then cx.npcs = {} end
  if type(cx.objects) ~= "table" then cx.objects = {} end
  if type(cx.spells) ~= "table" then cx.spells = {} end
  return cx
end

local function trimCodexMap(tbl, maxEntries)
  local count = 0
  local oldestKey, oldestTs = nil, nil
  for k, v in pairs(tbl) do
    count = count + 1
    local ts = (type(v) == "table" and tonumber(v.ts)) or 0
    if not oldestTs or ts < oldestTs then
      oldestTs = ts
      oldestKey = k
    end
  end
  if count > maxEntries and oldestKey ~= nil then
    tbl[oldestKey] = nil
  end
end

local function parseNpcIdFromGuid(guid)
  if type(guid) ~= "string" or guid == "" then return nil end
  local nid = string.match(guid, "^Creature%-%d+%-%d+%-%d+%-%d+%-(%d+)%-")
    or string.match(guid, "^Vehicle%-%d+%-%d+%-%d+%-%d+%-(%d+)%-")
  local num = nid and tonumber(nid)
  if num and num > 0 then return num end
  return nil
end

local function parseObjectIdFromGuid(guid)
  if type(guid) ~= "string" or guid == "" then return nil end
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
    if cnt < 16 then
      entry.spawns[skey] = { zone = zone, x = rx, y = ry, c = 1 }
    end
  end
end

local function parseItemIdFromLink(link)
  if type(link) == "number" and link > 0 then return math.floor(link) end
  if type(link) ~= "string" then return nil end
  local iid = string.match(link, "item:(%d+)")
  local num = iid and tonumber(iid)
  if num and num > 0 then return num end
  return nil
end

local function getCodexScanTooltip()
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

local function scanItemTooltipLines(itemId)
  local tip = getCodexScanTooltip()
  if not tip or not tip.SetHyperlink or not tip.NumLines then return nil end
  local lines = {}
  pcall(function()
    tip:SetOwner(WorldFrame, "ANCHOR_NONE")
    tip:ClearLines()
    tip:SetHyperlink("item:" .. tostring(itemId))
    local num = math.min(20, tonumber(tip:NumLines()) or 0)
    for i = 2, num do
      local leftFs = _G["LiteForgeCodexScanTipTextLeft" .. tostring(i)]
      local rightFs = _G["LiteForgeCodexScanTipTextRight" .. tostring(i)]
      local lt = leftFs and leftFs.GetText and leftFs:GetText()
      local rt = rightFs and rightFs.IsShown and rightFs:IsShown() and rightFs.GetText and rightFs:GetText()
      if type(lt) == "string" and lt ~= "" then
        local cleanL = string.gsub(lt, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "")
        if type(rt) == "string" and rt ~= "" then
          local cleanR = string.gsub(rt, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "")
          lines[#lines + 1] = cleanL .. "   " .. cleanR
        else
          lines[#lines + 1] = cleanL
        end
      end
    end
  end)
  return (#lines > 0) and lines or nil
end

local function recordCodexItem(linkOrId)
  local itemId = parseItemIdFromLink(linkOrId)
  if not itemId or not GetItemInfo then return nil end
  local cx = ensureCodexStore()
  local key = tostring(itemId)
  local existing = cx.items[key]
  if existing and type(existing.lines) == "table" and #existing.lines > 0 then
    return itemId
  end
  local ok, name, _, quality, iLevel, reqLevel, itemType, itemSubType, _, equipLoc, icon, sellPrice, classID, subClassID =
    pcall(GetItemInfo, itemId)
  if not ok or type(name) ~= "string" or name == "" then return itemId end

  local lines = nil
  if not (InCombatLockdown and InCombatLockdown()) then
    lines = scanItemTooltipLines(itemId)
  end

  cx.items[key] = {
    id = itemId,
    name = name,
    quality = tonumber(quality) or 1,
    ilvl = tonumber(iLevel) or 0,
    rlvl = tonumber(reqLevel) or 0,
    type = tostring(itemType or ""),
    subType = tostring(itemSubType or ""),
    equipLoc = tostring(equipLoc or ""),
    icon = icon and tostring(icon) or "",
    sell = tonumber(sellPrice) or 0,
    cls = tonumber(classID) or 0,
    sub = tonumber(subClassID) or 0,
    lines = lines or (existing and existing.lines) or nil,
    ts = (time and time()) or 0,
  }
  cx.updatedAt = (time and time()) or 0
  trimCodexMap(cx.items, MAX_CODEX_ITEMS)
  return itemId
end

local function recordCodexNpcUnit(unit)
  if not UnitGUID or not UnitName or not UnitExists then return nil end
  local okE, exists = pcall(UnitExists, unit)
  if not okE or not exists then return nil end
  if UnitIsPlayer and UnitIsPlayer(unit) then return nil end
  local guid = UnitGUID(unit)
  local npcId = parseNpcIdFromGuid(guid)
  if not npcId then return nil end
  local name = UnitName(unit)
  if type(name) ~= "string" or name == "" or name == "Unknown" then return nil end

  local cx = ensureCodexStore()
  local key = tostring(npcId)
  local entry = cx.npcs[key] or { id = npcId, kills = 0, drops = {}, vendor = {} }
  entry.name = name

  local lvl = (UnitLevel and tonumber(UnitLevel(unit))) or 0
  if lvl and lvl > 0 then
    entry.minL = (entry.minL and entry.minL > 0) and math.min(entry.minL, lvl) or lvl
    entry.maxL = (entry.maxL and entry.maxL > 0) and math.max(entry.maxL, lvl) or lvl
  elseif lvl == -1 then
    entry.maxL = math.max(entry.maxL or 0, 63)
  end

  local cls = (UnitClassification and UnitClassification(unit)) or "normal"
  if cls == "worldboss" or cls == "Boss" then entry.rank = 3
  elseif cls == "rareelite" then entry.rank = 2
  elseif cls == "rare" then entry.rank = 4
  elseif cls == "elite" then entry.rank = math.max(entry.rank or 0, 1)
  else entry.rank = entry.rank or 0 end

  if UnitCreatureType then
    local okC, ct = pcall(UnitCreatureType, unit)
    if okC and type(ct) == "string" and ct ~= "" and ct ~= "Not specified" then
      entry.ctype = ct
    end
  end
  if UnitHealthMax then
    local okH, hp = pcall(UnitHealthMax, unit)
    if okH and type(hp) == "number" and hp > 100 then
      entry.maxHp = math.max(tonumber(entry.maxHp) or 0, math.floor(hp))
    end
  end
  if UnitFactionGroup then
    local okF, fg = pcall(UnitFactionGroup, unit)
    if okF and (fg == "Alliance" or fg == "Horde") then
      entry.fac = fg
    elseif UnitReaction then
      local okR, react = pcall(UnitReaction, "player", unit)
      if okR and type(react) == "number" then
        entry.fac = (react >= 4) and "Neutral" or "Hostile"
      end
    end
  end
  if (not entry.sub or entry.sub == "") and unit == "mouseover" then
    local l2 = _G["GameTooltipTextLeft2"]
    local txt2 = l2 and l2.GetText and l2:GetText()
    if type(txt2) == "string" and txt2 ~= "" and not string.find(txt2, "^Level ") then
      local cleanSub = string.gsub(txt2, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "")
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
  trimCodexMap(cx.npcs, MAX_CODEX_NPCS)
  return npcId, guid, entry
end

local function scanCodexLoot()
  if not GetNumLootItems then return end
  local num = tonumber(GetNumLootItems()) or 0
  if num <= 0 then return end

  local cx = ensureCodexStore()
  local countedCorpseGuids = {}
  local fallbackNpcId, fallbackGuid = nil, nil
  if UnitGUID and UnitExists and UnitExists("target") and UnitIsDead and UnitIsDead("target") then
    fallbackGuid = UnitGUID("target")
    fallbackNpcId = parseNpcIdFromGuid(fallbackGuid)
    if fallbackNpcId then
      recordCodexNpcUnit("target")
    end
  end

  local curZone, _, px, py = getPlayerMapCoords()
  local nowT = (GetTime and GetTime()) or 0
  local recentObjName = (lastHoveredWorldObjectName and (nowT - lastHoveredWorldObjectAt) <= 12.0) and lastHoveredWorldObjectName or nil

  for slot = 1, num do
    local link = GetLootSlotLink and GetLootSlotLink(slot)
    local itemId = link and recordCodexItem(link)
    local slotHandled = false
    if GetLootSourceInfo then
      local okS, s1, s2, s3, s4 = pcall(GetLootSourceInfo, slot)
      if okS and type(s1) == "string" then
        local sources = { { s1, s2 }, { s3, s4 } }
        for _, pair in ipairs(sources) do
          local sGuid = pair[1]
          local nid = parseNpcIdFromGuid(sGuid)
          local oid = (not nid) and parseObjectIdFromGuid(sGuid) or nil
          if nid then
            slotHandled = true
            local nKey = tostring(nid)
            local nEntry = cx.npcs[nKey] or { id = nid, name = "", kills = 0, drops = {}, vendor = {}, ts = (time and time()) or 0 }
            cx.npcs[nKey] = nEntry
            if not seenLootGuids[sGuid] and not countedCorpseGuids[sGuid] then
              countedCorpseGuids[sGuid] = true
              nEntry.kills = (tonumber(nEntry.kills) or 0) + 1
            end
            if itemId and not seenLootGuids[sGuid] then
              if type(nEntry.drops) ~= "table" then nEntry.drops = {} end
              local ik = tostring(itemId)
              nEntry.drops[ik] = (tonumber(nEntry.drops[ik]) or 0) + 1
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
            if not seenLootGuids[sGuid] and not countedCorpseGuids[sGuid] then
              countedCorpseGuids[sGuid] = true
              oEntry.opens = (tonumber(oEntry.opens) or 0) + 1
            end
            if itemId and not seenLootGuids[sGuid] then
              if type(oEntry.drops) ~= "table" then oEntry.drops = {} end
              local ik = tostring(itemId)
              oEntry.drops[ik] = (tonumber(oEntry.drops[ik]) or 0) + 1
            end
            oEntry.ts = (time and time()) or 0
            cx.objects[oKey] = oEntry
            trimCodexMap(cx.objects, MAX_CODEX_OBJECTS)
          end
        end
      end
    end

    if not slotHandled and fallbackNpcId and fallbackGuid and not seenLootGuids[fallbackGuid] then
      local nEntry = cx.npcs[tostring(fallbackNpcId)]
      if nEntry then
        if not countedCorpseGuids[fallbackGuid] then
          countedCorpseGuids[fallbackGuid] = true
          nEntry.kills = (tonumber(nEntry.kills) or 0) + 1
        end
        if itemId then
          if type(nEntry.drops) ~= "table" then nEntry.drops = {} end
          local ik = tostring(itemId)
          nEntry.drops[ik] = (tonumber(nEntry.drops[ik]) or 0) + 1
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

local function scanCodexMerchant()
  if not GetMerchantNumItems then return end
  local npcId, _, nEntry = recordCodexNpcUnit("npc")
  if not npcId or not nEntry then
    npcId, _, nEntry = recordCodexNpcUnit("target")
  end
  local num = math.min(120, tonumber(GetMerchantNumItems()) or 0)
  for i = 1, num do
    local link = GetMerchantItemLink and GetMerchantItemLink(i)
    local itemId = link and recordCodexItem(link)
    if itemId and nEntry and GetMerchantItemInfo then
      local okI, _, _, price, quantity, _, _, extendedCost = pcall(GetMerchantItemInfo, i)
      if okI and type(price) == "number" and price > 0 and not extendedCost then
        if type(nEntry.vendor) ~= "table" then nEntry.vendor = {} end
        local unitPrice = (type(quantity) == "number" and quantity > 1) and math.floor(price / quantity + 0.5) or price
        nEntry.vendor[tostring(itemId)] = unitPrice
      end
    end
  end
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
  local npcId = recordCodexNpcUnit("npc") or recordCodexNpcUnit("target")
  local npcName = (UnitName and (UnitName("npc") or UnitName("target"))) or ""
  if isCompleteStage then
    if npcId then qEntry.endNpcId = npcId end
    if npcName ~= "" then qEntry.endNpc = npcName end
  else
    if npcId then qEntry.startNpcId = npcId end
    if npcName ~= "" then qEntry.startNpc = npcName end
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
        local iid = recordCodexItem(GetQuestItemLink("reward", i))
        if iid then rList[#rList + 1] = iid end
      end
      if #rList > 0 then qEntry.rewards = rList end
    end
  end
  if GetNumQuestChoices and GetQuestItemLink then
    local nCh = math.min(8, tonumber(GetNumQuestChoices()) or 0)
    if nCh > 0 then
      local cList = {}
      for i = 1, nCh do
        local iid = recordCodexItem(GetQuestItemLink("choice", i))
        if iid then cList[#cList + 1] = iid end
      end
      if #cList > 0 then qEntry.choices = cList end
    end
  end

  qEntry.ts = (time and time()) or 0
  cx.quests[key] = qEntry
  cx.updatedAt = qEntry.ts
  trimCodexMap(cx.quests, MAX_CODEX_QUESTS)
end

local function recordCodexSpellById(spellId, className, rankHint)
  if type(spellId) ~= "number" or spellId <= 0 then return end
  local cx = ensureCodexStore()
  local key = tostring(spellId)
  local existing = cx.spells[key]
  if existing and type(existing.lines) == "table" and #existing.lines > 0 then return end

  local name, rank, icon = nil, nil, nil
  if GetSpellInfo then
    local okS, n, r, ic = pcall(GetSpellInfo, spellId)
    if okS then name, rank, icon = n, r, ic end
  elseif C_Spell and C_Spell.GetSpellInfo then
    local okS, info = pcall(C_Spell.GetSpellInfo, spellId)
    if okS and type(info) == "table" then
      name = info.name
      icon = info.iconID
    end
  end
  if type(name) ~= "string" or name == "" then return end

  local lines, costTxt, rangeTxt, castTxt, cdTxt = {}, "", "", "", ""
  local tip = getCodexScanTooltip()
  if tip and tip.SetSpellByID and not (InCombatLockdown and InCombatLockdown()) then
    pcall(function()
      tip:SetOwner(WorldFrame, "ANCHOR_NONE")
      tip:ClearLines()
      tip:SetSpellByID(spellId)
      local num = math.min(14, tonumber(tip:NumLines()) or 0)
      for i = 2, num do
        local lf = _G["LiteForgeCodexScanTipTextLeft" .. tostring(i)]
        local rf = _G["LiteForgeCodexScanTipTextRight" .. tostring(i)]
        local lt = lf and lf.GetText and lf:GetText()
        local rt = rf and rf.IsShown and rf:IsShown() and rf.GetText and rf:GetText()
        local cl = (type(lt) == "string") and string.gsub(lt, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "") or ""
        local cr = (type(rt) == "string") and string.gsub(rt, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "") or ""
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
  trimCodexMap(cx.spells, MAX_CODEX_SPELLS)
end

local function scanCodexPassivePlayerState()
  if not LFC.isModuleActive("codex") or (InCombatLockdown and InCombatLockdown()) then return end
  local now = (GetTime and GetTime()) or 0
  if (now - lastPassiveSweepAt) < 15.0 then return end
  lastPassiveSweepAt = now

  -- 1. Equipped items & bags (budgeted up to 36 uncached items per sweep)
  local itemBudget = 36
  local cx = ensureCodexStore()
  if GetInventoryItemLink then
    for slot = 1, 19 do
      if itemBudget <= 0 then break end
      local okL, link = pcall(GetInventoryItemLink, "player", slot)
      local iid = okL and parseItemIdFromLink(link)
      if iid and not cx.items[tostring(iid)] then
        recordCodexItem(link)
        itemBudget = itemBudget - 1
      end
    end
  end
  local getNumSlots = (C_Container and C_Container.GetContainerNumSlots) or GetContainerNumSlots
  local getBagLink = (C_Container and C_Container.GetContainerItemLink) or GetContainerItemLink
  if getNumSlots and getBagLink and itemBudget > 0 then
    for bag = 0, 4 do
      if itemBudget <= 0 then break end
      local okN, nSlots = pcall(getNumSlots, bag)
      for slot = 1, (okN and tonumber(nSlots) or 0) do
        if itemBudget <= 0 then break end
        local okL, link = pcall(getBagLink, bag, slot)
        local iid = okL and parseItemIdFromLink(link)
        if iid and not cx.items[tostring(iid)] then
          recordCodexItem(link)
          itemBudget = itemBudget - 1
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
          local qEntry = cx.quests[qk]
          if not qEntry or not qEntry.qlvl then
            qEntry = qEntry or { id = questID }
            qEntry.name = title
            if type(level) == "number" and level > 0 then qEntry.qlvl = level end
            if currentHeaderZone ~= "" and (not qEntry.zone or qEntry.zone == "") then
              qEntry.zone = currentHeaderZone
            end
            qEntry.ts = (time and time()) or 0
            cx.quests[qk] = qEntry
            trimCodexMap(cx.quests, MAX_CODEX_QUESTS)
          end
        end
      end
    end
  end

  -- 3. Known Player Spellbook spells (budgeted up to 24 uncached spells per sweep)
  if GetNumSpellTabs and GetSpellTabInfo and GetSpellBookItemInfo then
    local playerClass = (UnitClass and UnitClass("player")) or ""
    local spellBudget = 24
    local okTabs, numTabs = pcall(GetNumSpellTabs)
    for t = 1, math.min(4, okTabs and tonumber(numTabs) or 0) do
      if spellBudget <= 0 then break end
      local okTab, _, _, offset, numSpells = pcall(GetSpellTabInfo, t)
      if okTab and type(offset) == "number" and type(numSpells) == "number" then
        for s = offset + 1, offset + numSpells do
          if spellBudget <= 0 then break end
          local okI, skillType, spellId = pcall(GetSpellBookItemInfo, s, "spell")
          if okI and skillType == "SPELL" and type(spellId) == "number" and spellId > 0 then
            if not cx.spells[tostring(spellId)] then
              local subName = GetSpellBookItemName and select(2, pcall(GetSpellBookItemName, s, "spell"))
              local rankHint = (GetSpellSubtext and GetSpellSubtext(spellId)) or nil
              local _ = subName
              recordCodexSpellById(spellId, playerClass, rankHint)
              spellBudget = spellBudget - 1
            end
          end
        end
      end
    end
  end

  -- 4. Auctionator Price Database passive bridge (budgeted up to 24 uncached AH items per sweep)
  if itemBudget > 0 and type(_G.AUCTIONATOR_PRICE_DATABASE) == "table" then
    for realmKey, realmTbl in pairs(_G.AUCTIONATOR_PRICE_DATABASE) do
      if itemBudget <= 0 then break end
      if realmKey ~= "__dbversion" and type(realmTbl) == "table" then
        for rawKey, _ in pairs(realmTbl) do
          if itemBudget <= 0 then break end
          local iid = tonumber(rawKey) or (type(rawKey) == "string" and tonumber(string.match(rawKey, "^(%d+)")))
          if iid and iid > 0 and not cx.items[tostring(iid)] then
            local recorded = recordCodexItem(iid)
            if recorded and cx.items[tostring(iid)] then
              itemBudget = itemBudget - 1
            end
          end
        end
      end
    end
  end
end

local function scanCodexAuctionList()
  if not GetNumAuctionItems or not GetAuctionItemLink or (InCombatLockdown and InCombatLockdown()) then return end
  local okN, batchCount = pcall(GetNumAuctionItems, "list")
  local count = (okN and tonumber(batchCount)) or 0
  for i = 1, math.min(50, count) do
    local okL, link = pcall(GetAuctionItemLink, "list", i)
    if okL and link then
      recordCodexItem(link)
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

-- Hook GameTooltip item & world-object hover passively out-of-combat when available
if GameTooltip and GameTooltip.HookScript then
  if GameTooltip.GetItem then
    pcall(function()
      GameTooltip:HookScript("OnTooltipSetItem", function(tip)
        if not LFC.isModuleActive("codex") or (InCombatLockdown and InCombatLockdown()) then return end
        local _, link = tip:GetItem()
        if link then pcall(recordCodexItem, link) end
      end)
    end)
  end
  pcall(function()
    GameTooltip:HookScript("OnShow", function()
      if not LFC.isModuleActive("codex") or (InCombatLockdown and InCombatLockdown()) then return end
      if UnitExists and UnitExists("mouseover") then return end
      local l1 = _G["GameTooltipTextLeft1"]
      local txt = l1 and l1.GetText and l1:GetText()
      if type(txt) == "string" and txt ~= "" then
        local clean = string.gsub(txt, "|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "")
        if #clean >= 3 and #clean <= 64 then
          lastHoveredWorldObjectName = clean
          lastHoveredWorldObjectAt = (GetTime and GetTime()) or 0
        end
      end
    end)
  end)
end

LFC.registerModule("codex", {
  sweep = scanCodexPassivePlayerState,
  onEnable = function() scheduleCodexPassiveSweep(1.0) end,
})

local codexFrame = CreateFrame("Frame")
for _, ev in ipairs({
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "BAG_UPDATE_DELAYED",
  "MERCHANT_SHOW",
  "AUCTION_ITEM_LIST_UPDATE",
  "LOOT_READY",
  "LOOT_OPENED",
  "QUEST_DETAIL",
  "QUEST_COMPLETE",
  "PLAYER_TARGET_CHANGED",
  "UPDATE_MOUSEOVER_UNIT",
}) do
  pcall(function() codexFrame:RegisterEvent(ev) end)
end

codexFrame:SetScript("OnEvent", function(_, event)
  if not LFC.isModuleActive("codex") then return end
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    scheduleCodexPassiveSweep(3.5)
  elseif event == "BAG_UPDATE_DELAYED" then
    scheduleCodexPassiveSweep(4.0)
  elseif event == "MERCHANT_SHOW" then
    pcall(scanCodexMerchant)
  elseif event == "AUCTION_ITEM_LIST_UPDATE" then
    pcall(scanCodexAuctionList)
  elseif event == "LOOT_READY" or event == "LOOT_OPENED" then
    pcall(scanCodexLoot)
  elseif event == "QUEST_DETAIL" then
    pcall(scanCodexOpenQuest, false)
  elseif event == "QUEST_COMPLETE" then
    pcall(scanCodexOpenQuest, true)
  elseif event == "PLAYER_TARGET_CHANGED" or event == "UPDATE_MOUSEOVER_UNIT" then
    if not (InCombatLockdown and InCombatLockdown()) then
      local now = (GetTime and GetTime()) or 0
      if event == "PLAYER_TARGET_CHANGED" or (now - lastUnitScanAt) >= 0.75 then
        lastUnitScanAt = now
        pcall(recordCodexNpcUnit, event == "PLAYER_TARGET_CHANGED" and "target" or "mouseover")
      end
    end
  end
end)
