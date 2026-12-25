-- LiteForge Companion Core: Shared hub, SavedVariables store, Minimap button & Child Addon Manager.
-- Like BigWigs, LiteForge Companion installs as a lightweight Core plus optional child addons
-- (LiteForgeCompanion_Cooldowns, LiteForgeCompanion_Guide, LiteForgeCompanion_Codex) that can be
-- enabled or disabled individually from this Core manager (/lc modules or right-click minimap) or WoW's AddOn list.

local Core = _G.LiteForgeCompanionCore or {}
_G.LiteForgeCompanionCore = Core

Core.VERSION = "0.79.4"
Core.MIN_COOLDOWN_SECONDS = 3600
Core.MAX_COOLDOWN_SECONDS = 14 * 86400
Core.UINT32_WRAP_SECONDS = 4294967.296
Core.UINT32_WRAP_INT = 4294967
Core.HISTORY_LIMIT = 60

local atan2 = math.atan2 or function(y, x)
  if x > 0 then return math.atan(y / x) end
  if x < 0 and y >= 0 then return math.atan(y / x) + math.pi end
  if x < 0 and y < 0 then return math.atan(y / x) - math.pi end
  if x == 0 and y > 0 then return math.pi / 2 end
  if x == 0 and y < 0 then return -math.pi / 2 end
  return 0
end
Core.atan2 = atan2

Core.CHILD_DEFS = {
  {
    key = "cooldowns",
    addonName = "LiteForgeCompanion_Cooldowns",
    title = "Tradeskill Cooldowns",
    color = "FF5EEAD4",
    desc = "Tracks 1h+ profession cooldowns (Arcanite, Mooncloth, Salt Shaker, etc.) across alts.",
  },
  {
    key = "guide",
    addonName = "LiteForgeCompanion_Guide",
    title = "Leveling Guide & HUD",
    color = "FFF5D78E",
    desc = "In-game 1-60 WoW Forever class/spec leveling HUD, quest sync & skill trainer guide.",
  },
  {
    key = "codex",
    addonName = "LiteForgeCompanion_Codex",
    title = "Passive Codex Collector",
    color = "FFC084FC",
    desc = "Out-of-combat passive item tooltips, spells, quests, NPC spawns & loot drop collector.",
  },
}

Core.modules = Core.modules or {}
local recordHooks = {}

function Core.registerRecordHook(fn)
  if type(fn) == "function" then
    recordHooks[#recordHooks + 1] = fn
  end
end

function Core.getClientTocVersion()
  if GetBuildInfo then
    local _, _, _, toc = GetBuildInfo()
    if type(toc) == "number" and toc > 0 then
      return toc
    end
  end
  return 0
end

function Core.isForeverClient()
  local toc = Core.getClientTocVersion()
  if toc >= 16000 and toc < 20000 then
    return true
  end
  local realm = (GetRealmName and GetRealmName()) or ""
  if string.find(string.lower(realm), "forever") ~= nil then
    return true
  end
  return false
end

-- WoW Forever (1.60.x) and Retail Midnight (12.0+) enforce strict Blizzard API
-- restrictions (forbidden CLEU, restricted nameplates/supertrack, and Secret Values).
function Core.isRestrictedApiClient()
  if Core.isForeverClient() then return true end
  local toc = Core.getClientTocVersion()
  if toc >= 120000 then return true end
  if _G.issecretvalue ~= nil or _G.C_Secrets ~= nil then return true end
  return false
end

function Core.isInRestrictedInstance()
  if not IsInInstance then return false end
  local ok, inInst, instType = pcall(IsInInstance)
  if not ok or not inInst then return false end
  return instType == "party" or instType == "raid" or instType == "arena" or instType == "pvp" or instType == "scenario"
end

function Core.isSecretValue(v)
  if v == nil then return false end
  if _G.issecretvalue then
    local ok, sec = pcall(_G.issecretvalue, v)
    if ok and sec then return true end
  end
  if _G.canaccessvalue then
    local ok, can = pcall(_G.canaccessvalue, v)
    if ok and not can then return true end
  end
  if type(v) == "table" and _G.issecrettable then
    local ok, secT = pcall(_G.issecrettable, v)
    if ok and secT then return true end
  end
  return false
end

function Core.isSafeString(v)
  return (not Core.isSecretValue(v)) and type(v) == "string"
end

function Core.isSafeNumber(v)
  return (not Core.isSecretValue(v)) and type(v) == "number"
end

function Core.normalizeRaceKey(raceFile, raceName)
  local raw = string.lower(string.gsub(tostring(raceFile or raceName or ""), "%s+", ""))
  if raw == "tauren" then return "tauren" end
  if raw == "orc" then return "orc" end
  if raw == "troll" then return "troll" end
  if raw == "scourge" or raw == "undead" or raw == "forsaken" then return "undead" end
  if raw == "skyborne" then return "skyborne" end
  if raw == "human" then return "human" end
  if raw == "dwarf" then return "dwarf" end
  if raw == "nightelf" then return "nightelf" end
  if raw == "gnome" then return "gnome" end
  return nil
end

function Core.getCharKey()
  local name = UnitName and UnitName("player")
  if not name or name == "" or name == "Unknown" or (UNKNOWNOBJECT and name == UNKNOWNOBJECT) then
    return nil
  end
  local realm = (GetRealmName and GetRealmName()) or ""
  realm = string.gsub(realm, "^%s*(.-)%s*$", "%1")
  if realm == "" or string.lower(realm) == "unknown" then
    if Core.isForeverClient() then
      realm = "Forever"
    else
      -- Realm not yet populated during early login; skip creating a bogus "Unknown - Name" record
      return nil
    end
  end
  return realm .. " - " .. name, name, realm
end

local KNOWN_PRIMARY_SECONDARY_PROFS = {
  ["alchemy"] = true,
  ["blacksmithing"] = true,
  ["enchanting"] = true,
  ["engineering"] = true,
  ["herbalism"] = true,
  ["inscription"] = true,
  ["jewelcrafting"] = true,
  ["leatherworking"] = true,
  ["mining"] = true,
  ["skinning"] = true,
  ["tailoring"] = true,
  ["cooking"] = true,
  ["first aid"] = true,
  ["fishing"] = true,
  ["archaeology"] = true,
}

Core.KNOWN_PROFESSIONS_SET = KNOWN_PRIMARY_SECONDARY_PROFS

--- Returns (learnedMap, isReliable) where learnedMap maps lowercased profession name -> skill rank.
--- isReliable is true only when the WoW API returned a valid skill/profession table for the player.
function Core.getPlayerLearnedProfessions()
  local learned = {}
  local sawAnySkillData = false

  if GetNumSkillLines and GetSkillLineInfo then
    local okN, numSkills = pcall(GetNumSkillLines)
    if okN and type(numSkills) == "number" and numSkills > 0 then
      sawAnySkillData = true
      for si = 1, numSkills do
        local okSk, skName, isHeader, _, skRank, _, skMod = pcall(GetSkillLineInfo, si)
        if okSk and not isHeader and type(skName) == "string" and skName ~= "" then
          local lowSk = string.lower(skName)
          if KNOWN_PRIMARY_SECONDARY_PROFS[lowSk] then
            learned[lowSk] = math.floor((tonumber(skRank) or 0) + (tonumber(skMod) or 0))
          end
        end
      end
    end
  end

  if (not sawAnySkillData) and GetProfessions and GetProfessionInfo then
    local okPr, p1, p2, arch, fish, cook = pcall(GetProfessions)
    if okPr then
      sawAnySkillData = true
      local idxs = { p1, p2, cook, fish, arch }
      for _, idx in ipairs(idxs) do
        if type(idx) == "number" then
          local okPi, pName, _, pRank = pcall(GetProfessionInfo, idx)
          if okPi and type(pName) == "string" and pName ~= "" then
            learned[string.lower(pName)] = math.floor(tonumber(pRank) or 0)
          end
        end
      end
    end
  end

  return learned, sawAnySkillData
end

function Core.getPlayerMapCoords()
  local curZone = (GetRealZoneText and GetRealZoneText()) or (GetZoneText and GetZoneText()) or ""
  local curSubZone = (GetSubZoneText and GetSubZoneText()) or ""
  if not Core.isSafeString(curZone) then curZone = "" end
  if not Core.isSafeString(curSubZone) then curSubZone = "" end
  local px, py = nil, nil
  if Core.isRestrictedApiClient() and Core.isInRestrictedInstance() then
    return curZone, curSubZone, nil, nil
  end
  if C_Map and C_Map.GetBestMapForUnit and C_Map.GetPlayerMapPosition then
    local okM, mapId = pcall(C_Map.GetBestMapForUnit, "player")
    if okM and Core.isSafeNumber(mapId) and mapId > 0 then
      local okP, pos = pcall(C_Map.GetPlayerMapPosition, mapId, "player")
      if okP and pos and not Core.isSecretValue(pos) and pos.GetXY then
        local okXY, x, y = pcall(pos.GetXY, pos)
        if okXY and Core.isSafeNumber(x) and Core.isSafeNumber(y) and (x > 0 or y > 0) then
          px, py = x * 100, y * 100
        end
      end
    end
  end
  return curZone, curSubZone, px, py
end

function Core.sanitizeReadyAt(readyAt, refTime)
  if type(readyAt) ~= "number" or readyAt <= 0 then
    return 0
  end
  if type(refTime) == "number" and refTime > 0 and readyAt > refTime + Core.MAX_COOLDOWN_SECONDS then
    local unwrapped = readyAt - Core.UINT32_WRAP_INT
    if unwrapped >= refTime - (90 * 86400) and unwrapped <= refTime + Core.MAX_COOLDOWN_SECONDS then
      return math.floor(unwrapped)
    end
    return math.floor(refTime)
  end
  return math.floor(readyAt)
end

function Core.sanitizeAllSavedCooldowns(now)
  if type(LiteForgeCompanionDB) ~= "table" or type(LiteForgeCompanionDB.characters) ~= "table" then
    return
  end
  for charKey, charRec in pairs(LiteForgeCompanionDB.characters) do
    local isGhostKey = charKey == "Unknown - Unknown"
      or string.find(charKey, " %- Unknown$") ~= nil
      or string.find(charKey, "^Unknown %- ") ~= nil
      or string.find(charKey, "^ %- ") ~= nil
      or (type(charRec) == "table" and type(charRec.realm) == "string" and string.lower(charRec.realm) == "unknown")
    if isGhostKey then
      LiteForgeCompanionDB.characters[charKey] = nil
    elseif type(charRec) == "table" and type(charRec.cooldowns) == "table" then
      local charRef = (type(charRec.lastSeen) == "number" and charRec.lastSeen > 0) and charRec.lastSeen or now
      local normalized = {}
      for _, cd in pairs(charRec.cooldowns) do
        if type(cd) == "table" and type(cd.name) == "string" and cd.name ~= "" then
          local cdRef = (type(cd.recordedAt) == "number" and cd.recordedAt > 0) and cd.recordedAt or charRef
          local cleanReady = Core.sanitizeReadyAt(cd.readyAt, cdRef)
          if cleanReady > now + Core.MAX_COOLDOWN_SECONDS then
            cleanReady = Core.sanitizeReadyAt(cleanReady, now)
          end
          if cleanReady > 0 then
            local normKey = "cd:" .. string.lower(cd.name)
            local prev = normalized[normKey]
            if not prev or cleanReady > prev.readyAt then
              normalized[normKey] = {
                name = cd.name,
                profession = tostring(cd.profession or "Trade Skill"),
                readyAt = cleanReady,
                duration = (type(cd.duration) == "number" and cd.duration > 0 and cd.duration <= Core.MAX_COOLDOWN_SECONDS) and math.floor(cd.duration) or nil,
                recordedAt = (type(cd.recordedAt) == "number" and cd.recordedAt > 0) and math.floor(cd.recordedAt) or nil,
              }
            end
          end
        end
      end
      charRec.cooldowns = normalized
    end
  end
end

local function updateCharacterTelemetry(rec)
  local classFile
  if UnitClass then
    local _
    _, classFile = UnitClass("player")
  end
  local raceName, raceFile
  if UnitRace then
    raceName, raceFile = UnitRace("player")
  end
  local raceKey = Core.normalizeRaceKey(raceFile, raceName)
  local level = (UnitLevel and UnitLevel("player")) or 0
  local xp = UnitXP and UnitXP("player") or nil
  local xpMax = UnitXPMax and UnitXPMax("player") or nil
  local zone = (GetRealZoneText and GetRealZoneText()) or (GetZoneText and GetZoneText()) or nil
  local subZone = (GetSubZoneText and GetSubZoneText()) or nil
  local bindLoc = (GetBindLocation and GetBindLocation()) or nil

  rec.class = classFile or rec.class or "UNKNOWN"
  rec.race = raceFile or raceName or rec.race
  if raceKey then
    rec.raceKey = raceKey
  end
  if level and level > 0 then
    rec.level = level
  end
  if type(xp) == "number" then rec.xp = xp end
  if type(xpMax) == "number" and xpMax > 0 then rec.xpMax = xpMax end
  if zone and zone ~= "" then rec.zone = zone end
  if subZone and subZone ~= "" then rec.subZone = subZone else rec.subZone = nil end
  if bindLoc and bindLoc ~= "" then rec.bindLocation = bindLoc end

  if C_Map and C_Map.GetBestMapForUnit and C_Map.GetPlayerMapPosition then
    local ok, mapId = pcall(C_Map.GetBestMapForUnit, "player")
    if ok and mapId then
      local okPos, pos = pcall(C_Map.GetPlayerMapPosition, mapId, "player")
      if okPos and pos and pos.GetXY then
        local px, py = pos:GetXY()
        if type(px) == "number" and type(py) == "number" and (px > 0 or py > 0) then
          rec.x = math.floor(px * 1000 + 0.5) / 10
          rec.y = math.floor(py * 1000 + 0.5) / 10
          rec.mapId = mapId
        end
      end
    end
  end
end

local function normalizeArmoryIcon(rawIcon)
  if rawIcon == nil then return "" end
  local s = tostring(rawIcon)
  if s == "" or s == "0" then return "" end
  if string.match(s, "^%d+$") then return s end
  s = string.gsub(s, "\\", "/")
  s = string.gsub(s, "^[Ii][Nn][Tt][Ee][Rr][Ff][Aa][Cc][Ee]/[Ii][Cc][Oo][Nn][Ss]/", "")
  s = string.gsub(s, "%.[Bb][Ll][Pp]$", "")
  s = string.gsub(s, "%.[Tt][Gg][Aa]$", "")
  return string.lower(s)
end

local function stripArmoryColors(s)
  if type(s) ~= "string" or s == "" then return "" end
  local clean = string.gsub(s, "|c%x%x%x%x%x%x%x%x", "")
  clean = string.gsub(clean, "|r", "")
  clean = string.gsub(clean, "^%s*(.-)%s*$", "%1")
  return clean
end

local armoryScanTip = nil
local lastArmorySnapshotAt = 0

local function getArmoryScanTooltip()
  if Core.isRestrictedApiClient() and C_TooltipInfo and C_TooltipInfo.GetInventoryItem then
    return nil
  end
  if armoryScanTip then return armoryScanTip end
  if not CreateFrame or not WorldFrame then return nil end
  local ok, tip = pcall(function()
    local t = CreateFrame("GameTooltip", "LiteForgeArmoryScanTip", nil, "GameTooltipTemplate")
    if t and t.SetOwner then
      t:SetOwner(WorldFrame, "ANCHOR_NONE")
    end
    return t
  end)
  if ok and tip then
    armoryScanTip = tip
    return tip
  end
  return nil
end

local KNOWN_PROFESSIONS = {
  ["alchemy"] = true,
  ["blacksmithing"] = true,
  ["enchanting"] = true,
  ["engineering"] = true,
  ["herbalism"] = true,
  ["inscription"] = true,
  ["jewelcrafting"] = true,
  ["leatherworking"] = true,
  ["mining"] = true,
  ["skinning"] = true,
  ["tailoring"] = true,
  ["cooking"] = true,
  ["first aid"] = true,
  ["fishing"] = true,
}

function Core.captureArmorySnapshot(force)
  if (InCombatLockdown and InCombatLockdown()) or (UnitAffectingCombat and UnitAffectingCombat("player")) then
    return false
  end
  local now = (GetTime and GetTime()) or (time and time()) or 0
  if not force and lastArmorySnapshotAt > 0 and (now - lastArmorySnapshotAt) < 2.5 then
    return false
  end
  local key, name, realm = Core.getCharKey()
  if not key then return false end
  local db = Core.ensureDB()
  local rec = db.characters[key]
  if type(rec) ~= "table" then
    rec = Core.ensureCharacterRecord()
    if type(rec) ~= "table" then return false end
  end
  lastArmorySnapshotAt = now

  local className, classFile = nil, nil
  if UnitClass then
    className, classFile = UnitClass("player")
  end
  local raceName, raceFile = nil, nil
  if UnitRace then
    raceName, raceFile = UnitRace("player")
  end
  local faction = nil
  if UnitFactionGroup then
    faction = UnitFactionGroup("player")
  end
  local guildName = nil
  if GetGuildInfo then
    guildName = GetGuildInfo("player")
  end
  local titleText = nil
  if GetCurrentTitle and GetTitleName then
    local okT, curTitle = pcall(GetCurrentTitle)
    if okT and type(curTitle) == "number" and curTitle > 0 then
      local okN, tName = pcall(GetTitleName, curTitle)
      if okN and type(tName) == "string" then
        tName = string.gsub(tName, "%%s", "")
        tName = string.gsub(tName, "^[%s,]+", "")
        tName = string.gsub(tName, "[%s,]+$", "")
        if tName ~= "" then titleText = tName end
      end
    end
  end
  if not titleText and UnitPVPRank and GetPVPRankInfo then
    local okR, rank = pcall(UnitPVPRank, "player")
    if okR and type(rank) == "number" and rank > 0 then
      local okI, rName = pcall(GetPVPRankInfo, rank)
      if okI and type(rName) == "string" and rName ~= "" then
        titleText = rName
      end
    end
  end

  -- 1. Equipment Slots (1..19)
  local equipment = {}
  local tip = getArmoryScanTooltip()
  local getInfo = GetItemInfo or (C_Item and C_Item.GetItemInfo)
  local getInstant = (C_Item and C_Item.GetItemInfoInstant) or GetItemInfoInstant

  for slot = 1, 19 do
    local link = GetInventoryItemLink and GetInventoryItemLink("player", slot) or nil
    local itemId = nil
    local enchantId = 0
    if type(link) == "string" and link ~= "" then
      local idStr, enchStr = string.match(link, "item:(%d+):(%d*)")
      itemId = idStr and tonumber(idStr) or nil
      enchantId = (enchStr and enchStr ~= "" and tonumber(enchStr)) or 0
    end
    if (not itemId or itemId <= 0) and GetInventoryItemID then
      local okId, rawId = pcall(GetInventoryItemID, "player", slot)
      if okId and type(rawId) == "number" and rawId > 0 then
        itemId = rawId
      end
    end

    if itemId and itemId > 0 then
      local iName, iQual, iLvl, rLvl, iType, iSubType, equipLoc, iconTex = nil, 1, 0, 0, "", "", "", ""
      if getInfo then
        local okI, n, _, q, il, rl, it, ist, _, el, ic = pcall(getInfo, link or itemId)
        if okI and type(n) == "string" and n ~= "" then
          iName = n
          iQual = tonumber(q) or 1
          iLvl = tonumber(il) or 0
          rLvl = tonumber(rl) or 0
          iType = tostring(it or "")
          iSubType = tostring(ist or "")
          equipLoc = tostring(el or "")
          iconTex = normalizeArmoryIcon(ic)
        end
      end
      if getInstant and (iconTex == "" or equipLoc == "") then
        local okInst, _, instType, instSub, instLoc, instFdid = pcall(getInstant, itemId)
        if okInst then
          if iType == "" and instType then iType = tostring(instType) end
          if iSubType == "" and instSub then iSubType = tostring(instSub) end
          if equipLoc == "" and instLoc then equipLoc = tostring(instLoc) end
          if iconTex == "" and instFdid then iconTex = normalizeArmoryIcon(instFdid) end
        end
      end
      if iconTex == "" and GetInventoryItemTexture then
        local okTx, tx = pcall(GetInventoryItemTexture, "player", slot)
        if okTx and tx then iconTex = normalizeArmoryIcon(tx) end
      end

      local lines = {}
      local enchantText = ""
      if C_TooltipInfo and C_TooltipInfo.GetInventoryItem then
        local okTt, ttData = pcall(C_TooltipInfo.GetInventoryItem, "player", slot)
        if okTt and not Core.isSecretValue(ttData) and type(ttData) == "table" and type(ttData.lines) == "table" then
          if (not iName or iName == "") and type(ttData.lines[1]) == "table" and Core.isSafeString(ttData.lines[1].leftText) then
            local rawTitle = stripArmoryColors(ttData.lines[1].leftText)
            if rawTitle ~= "" and rawTitle ~= "Retrieving item information" then
              iName = rawTitle
            end
          end
          for li = 2, math.min(28, #ttData.lines) do
            local entry = ttData.lines[li]
            if not Core.isSecretValue(entry) and type(entry) == "table" then
              local cleanL = Core.isSafeString(entry.leftText) and stripArmoryColors(entry.leftText) or ""
              local cleanR = Core.isSafeString(entry.rightText) and stripArmoryColors(entry.rightText) or ""
              if cleanL ~= "" and cleanL ~= "Retrieving item information" then
                local explicitEnch = string.match(cleanL, "^Enchanted:%s*(.+)$")
                if explicitEnch and explicitEnch ~= "" then
                  enchantText = explicitEnch
                elseif enchantId > 0 and enchantText == "" and type(entry.leftColor) == "table" then
                  local r = tonumber(entry.leftColor.r) or 1
                  local g = tonumber(entry.leftColor.g) or 1
                  local b = tonumber(entry.leftColor.b) or 1
                  if r < 0.25 and g > 0.80 and b < 0.25 then
                    local low = string.lower(cleanL)
                    if not string.match(low, "^equip:")
                      and not string.match(low, "^use:")
                      and not string.match(low, "^chance on hit:")
                      and not string.match(low, "^socket bonus:")
                      and not string.match(low, "^%(%d+%)%s*set:")
                      and not string.match(low, "^set:")
                      and not string.match(low, "^<")
                    then
                      enchantText = cleanL
                    end
                  end
                end
                if cleanR ~= "" then
                  lines[#lines + 1] = cleanL .. "   " .. cleanR
                else
                  lines[#lines + 1] = cleanL
                end
              end
            end
          end
        end
      elseif tip and tip.SetInventoryItem and tip.NumLines then
        pcall(function()
          tip:SetOwner(WorldFrame, "ANCHOR_NONE")
          tip:ClearLines()
          tip:SetInventoryItem("player", slot)
          local num = math.min(28, tonumber(tip:NumLines()) or 0)
          if (not iName or iName == "") and num >= 1 then
            local titleFs = _G["LiteForgeArmoryScanTipTextLeft1"]
            local rawTitle = titleFs and titleFs.GetText and stripArmoryColors(titleFs:GetText()) or ""
            if rawTitle ~= "" and rawTitle ~= "Retrieving item information" then
              iName = rawTitle
            end
          end
          for li = 2, num do
            local leftFs = _G["LiteForgeArmoryScanTipTextLeft" .. tostring(li)]
            local rightFs = _G["LiteForgeArmoryScanTipTextRight" .. tostring(li)]
            local lt = leftFs and leftFs.GetText and leftFs:GetText()
            local rt = rightFs and rightFs.IsShown and rightFs:IsShown() and rightFs.GetText and rightFs:GetText()
            local cleanL = stripArmoryColors(lt)
            local cleanR = stripArmoryColors(rt)
            if cleanL ~= "" and cleanL ~= "Retrieving item information" then
              local explicitEnch = string.match(cleanL, "^Enchanted:%s*(.+)$")
              if explicitEnch and explicitEnch ~= "" then
                enchantText = explicitEnch
              elseif enchantId > 0 and enchantText == "" and leftFs and leftFs.GetTextColor then
                local r, g, b = leftFs:GetTextColor()
                if type(r) == "number" and type(g) == "number" and type(b) == "number" then
                  if r < 0.25 and g > 0.80 and b < 0.25 then
                    local low = string.lower(cleanL)
                    if not string.match(low, "^equip:")
                      and not string.match(low, "^use:")
                      and not string.match(low, "^chance on hit:")
                      and not string.match(low, "^socket bonus:")
                      and not string.match(low, "^%(%d+%)%s*set:")
                      and not string.match(low, "^set:")
                      and not string.match(low, "^<")
                    then
                      enchantText = cleanL
                    end
                  end
                end
              end
              if cleanR ~= "" then
                lines[#lines + 1] = cleanL .. "   " .. cleanR
              else
                lines[#lines + 1] = cleanL
              end
            end
          end
        end)
      end

      equipment[#equipment + 1] = {
        slot = slot,
        id = itemId,
        name = iName or ("Item #" .. tostring(itemId)),
        q = iQual,
        ilvl = iLvl,
        rlvl = rLvl,
        icon = iconTex,
        equipLoc = equipLoc,
        type = iType,
        subType = iSubType,
        enchantId = enchantId,
        enchantText = enchantText,
        lines = lines,
      }
    end
  end

  -- 2. Talents (Classic/Forever 3-tree grid + C_Traits modern tree + Retail Specialization fallback)
  local talents = { specName = "", summary = "", trees = {} }
  local activeGroup = (GetActiveTalentGroup and GetActiveTalentGroup()) or 1
  local numTabs = (GetNumTalentTabs and GetNumTalentTabs()) or 0
  local totalGridPts = 0
  if type(numTabs) == "number" and numTabs > 0 and GetTalentTabInfo then
    local bestPts = -1
    local bestSpec = ""
    local ptsSummary = {}
    for t = 1, numTabs do
      local okTab, a1, a2, a3, a4, a5 = pcall(GetTalentTabInfo, t, false, false, activeGroup)
      if not okTab then
        okTab, a1, a2, a3, a4, a5 = pcall(GetTalentTabInfo, t)
      end
      local tabName, tabIcon, tabPts
      if type(a1) == "number" then
        tabName = tostring(a2 or ("Tree " .. tostring(t)))
        tabIcon = normalizeArmoryIcon(a4)
        tabPts = tonumber(a5) or 0
      else
        tabName = tostring(a1 or ("Tree " .. tostring(t)))
        tabIcon = normalizeArmoryIcon(a2)
        tabPts = tonumber(a3) or 0
      end
      local ranks = {}
      local countedPts = 0
      local nTal = (GetNumTalents and GetNumTalents(t)) or 0
      if GetTalentInfo and type(nTal) == "number" and nTal > 0 then
        for ti = 1, nTal do
          local okTi, _, _, tier, col, currRank = pcall(GetTalentInfo, t, ti, false, false, activeGroup)
          if not okTi then
            okTi, _, _, tier, col, currRank = pcall(GetTalentInfo, t, ti)
          end
          local rk = tonumber(currRank) or 0
          if okTi and rk > 0 and type(tier) == "number" and type(col) == "number" then
            local nodeKey = tostring(math.max(0, tier - 1)) .. ":" .. tostring(math.max(0, col - 1))
            ranks[nodeKey] = rk
            countedPts = countedPts + rk
          end
        end
      end
      if countedPts > tabPts then tabPts = countedPts end
      totalGridPts = totalGridPts + tabPts
      ptsSummary[#ptsSummary + 1] = tostring(tabPts)
      if tabPts > bestPts and tabPts > 0 then
        bestPts = tabPts
        bestSpec = tabName
      end
      talents.trees[#talents.trees + 1] = {
        name = tabName,
        points = tabPts,
        icon = tabIcon,
        ranks = ranks,
      }
    end
    talents.specName = bestSpec
    talents.summary = table.concat(ptsSummary, " / ")
  end

  -- Modern C_ClassTalents / C_Traits fallback (Retail & WoW Forever 1.60.1 trait trees)
  if totalGridPts == 0 and C_ClassTalents and C_Traits and C_ClassTalents.GetActiveConfigID and C_Traits.GetConfigInfo and C_Traits.GetTreeNodes and C_Traits.GetNodeInfo then
    local okCfgId, cfgId = pcall(C_ClassTalents.GetActiveConfigID)
    if okCfgId and type(cfgId) == "number" and cfgId > 0 then
      local okCfg, cfgInfo = pcall(C_Traits.GetConfigInfo, cfgId)
      if okCfg and type(cfgInfo) == "table" and type(cfgInfo.treeIDs) == "table" and #cfgInfo.treeIDs > 0 then
        local traitTrees = {}
        local ptsSummary = {}
        local specName = ""
        if GetSpecialization and GetSpecializationInfo then
          local okSp, specIdx = pcall(GetSpecialization)
          if okSp and type(specIdx) == "number" and specIdx > 0 then
            local okInfo, _, spName = pcall(GetSpecializationInfo, specIdx)
            if okInfo and type(spName) == "string" then specName = spName end
          end
        end
        for idxT, treeId in ipairs(cfgInfo.treeIDs) do
          local okNodes, nodeIds = pcall(C_Traits.GetTreeNodes, treeId)
          if okNodes and type(nodeIds) == "table" then
            local ranks = {}
            local treePts = 0
            for _, nodeId in ipairs(nodeIds) do
              local okNi, ni = pcall(C_Traits.GetNodeInfo, cfgId, nodeId)
              if okNi and type(ni) == "table" then
                local rk = tonumber(ni.ranksPurchased) or tonumber(ni.activeRank) or 0
                if rk > 0 then
                  local key = tostring(nodeId)
                  if type(ni.posY) == "number" and type(ni.posX) == "number" then
                    key = tostring(math.floor(ni.posY)) .. ":" .. tostring(math.floor(ni.posX))
                  end
                  ranks[key] = rk
                  treePts = treePts + rk
                end
              end
            end
            if treePts > 0 or idxT == 1 then
              ptsSummary[#ptsSummary + 1] = tostring(treePts)
              traitTrees[#traitTrees + 1] = {
                name = (idxT == 1 and specName ~= "" and specName) or ("Tree " .. tostring(idxT)),
                points = treePts,
                icon = "",
                ranks = ranks,
              }
            end
          end
        end
        if #traitTrees > 0 then
          talents.trees = traitTrees
          talents.specName = specName ~= "" and specName or talents.specName
          talents.summary = table.concat(ptsSummary, " / ")
        end
      end
    end
  end

  if #talents.trees == 0 and GetSpecialization and GetSpecializationInfo then
    local okSp, specIdx = pcall(GetSpecialization)
    if okSp and type(specIdx) == "number" and specIdx > 0 then
      local okInfo, _, spName, _, spIcon = pcall(GetSpecializationInfo, specIdx)
      if okInfo and type(spName) == "string" then
        talents.specName = spName
        talents.summary = spName
        talents.trees[1] = {
          name = spName,
          points = 1,
          icon = normalizeArmoryIcon(spIcon),
          ranks = {},
        }
      end
    end
  end

  -- 3. Character Stats
  local function readUnitStat(idx)
    if not UnitStat then return 0 end
    local okS, baseS, effS = pcall(UnitStat, "player", idx)
    if not okS then return 0 end
    return math.floor(tonumber(effS) or tonumber(baseS) or 0)
  end

  local armorVal = 0
  if UnitArmor then
    local okA, baseA, effA = pcall(UnitArmor, "player")
    if okA then armorVal = math.floor(tonumber(effA) or tonumber(baseA) or 0) end
  end

  local apVal = 0
  if UnitAttackPower then
    local okAp, baseAp, posAp, negAp = pcall(UnitAttackPower, "player")
    if okAp then
      apVal = math.floor((tonumber(baseAp) or 0) + (tonumber(posAp) or 0) + (tonumber(negAp) or 0))
    end
  end

  local maxSp = 0
  if GetSpellBonusDamage then
    for school = 2, 7 do
      local okSd, sd = pcall(GetSpellBonusDamage, school)
      if okSd and type(sd) == "number" and sd > maxSp then
        maxSp = math.floor(sd)
      end
    end
  end

  local healSp = 0
  if GetSpellBonusHealing then
    local okSh, sh = pcall(GetSpellBonusHealing)
    if okSh and type(sh) == "number" then healSp = math.floor(sh) end
  end

  local meleeCrit = 0
  if GetCritChance then
    local okMc, mc = pcall(GetCritChance)
    if okMc and type(mc) == "number" then meleeCrit = math.floor(mc * 100 + 0.5) / 100 end
  end

  local spellCrit = 0
  if GetSpellCritChance then
    for school = 2, 7 do
      local okSc, sc = pcall(GetSpellCritChance, school)
      if okSc and type(sc) == "number" and sc > spellCrit then
        spellCrit = math.floor(sc * 100 + 0.5) / 100
      end
    end
  end

  local dodgePct, parryPct, blockPct = 0, 0, 0
  if GetDodgeChance then
    local okD, d = pcall(GetDodgeChance)
    if okD and type(d) == "number" then dodgePct = math.floor(d * 100 + 0.5) / 100 end
  end
  if GetParryChance then
    local okP, p = pcall(GetParryChance)
    if okP and type(p) == "number" then parryPct = math.floor(p * 100 + 0.5) / 100 end
  end
  if GetBlockChance then
    local okB, b = pcall(GetBlockChance)
    if okB and type(b) == "number" then blockPct = math.floor(b * 100 + 0.5) / 100 end
  end

  local defVal = 0
  if UnitDefense then
    local okDef, baseDef, modDef = pcall(UnitDefense, "player")
    if okDef then
      defVal = math.floor((tonumber(baseDef) or 0) + (tonumber(modDef) or 0))
    end
  end

  local pTypeLabel = "Mana"
  if UnitPowerType then
    local okPt, pt, ptToken = pcall(UnitPowerType, "player")
    if okPt then
      local pTypeNum = tonumber(pt) or 0
      if pTypeNum == 1 or ptToken == "RAGE" then pTypeLabel = "Rage"
      elseif pTypeNum == 2 or ptToken == "FOCUS" then pTypeLabel = "Focus"
      elseif pTypeNum == 3 or ptToken == "ENERGY" then pTypeLabel = "Energy"
      elseif pTypeNum == 6 or ptToken == "RUNIC_POWER" then pTypeLabel = "Runic Power"
      else pTypeLabel = "Mana" end
    end
  end

  local rawMaxHp = (UnitHealthMax and UnitHealthMax("player")) or 0
  local maxHp = Core.isSafeNumber(rawMaxHp) and rawMaxHp or 0
  local maxPow = (UnitPowerMax and UnitPowerMax("player")) or (UnitManaMax and UnitManaMax("player")) or 0

  local stats = {
    health = tonumber(maxHp) or 0,
    power = tonumber(maxPow) or 0,
    powerType = pTypeLabel,
    armor = armorVal,
    strength = readUnitStat(1),
    agility = readUnitStat(2),
    stamina = readUnitStat(3),
    intellect = readUnitStat(4),
    spirit = readUnitStat(5),
    attackPower = apVal,
    spellPower = maxSp,
    healingPower = healSp,
    critPct = meleeCrit,
    spellCritPct = spellCrit,
    dodgePct = dodgePct,
    parryPct = parryPct,
    blockPct = blockPct,
    defense = defVal,
  }

  -- 4. Professions
  local professions = {}
  if GetNumSkillLines and GetSkillLineInfo then
    local okN, numSkills = pcall(GetNumSkillLines)
    if okN and type(numSkills) == "number" and numSkills > 0 then
      for si = 1, numSkills do
        local okSk, skName, isHeader, _, skRank, _, skMod, skMax = pcall(GetSkillLineInfo, si)
        if okSk and not isHeader and type(skName) == "string" then
          local lowSk = string.lower(skName)
          if KNOWN_PROFESSIONS[lowSk] then
            professions[#professions + 1] = {
              name = skName,
              rank = math.floor((tonumber(skRank) or 0) + (tonumber(skMod) or 0)),
              maxRank = math.floor(tonumber(skMax) or 0),
            }
          elseif lowSk == "defense" and stats.defense == 0 then
            stats.defense = math.floor((tonumber(skRank) or 0) + (tonumber(skMod) or 0))
          end
        end
      end
    end
  elseif GetProfessions and GetProfessionInfo then
    local okPr, p1, p2, arch, fish, cook = pcall(GetProfessions)
    if okPr then
      local idxs = { p1, p2, cook, fish, arch }
      for _, idx in ipairs(idxs) do
        if type(idx) == "number" then
          local okPi, pName, _, pRank, pMax = pcall(GetProfessionInfo, idx)
          if okPi and type(pName) == "string" and pName ~= "" then
            professions[#professions + 1] = {
              name = pName,
              rank = math.floor(tonumber(pRank) or 0),
              maxRank = math.floor(tonumber(pMax) or 0),
            }
          end
        end
      end
    end
  end

  local prevArmory = type(rec.armory) == "table" and rec.armory or nil
  rec.armory = {
    updatedAt = (time and time()) or 0,
    name = name,
    realm = realm,
    level = (UnitLevel and UnitLevel("player")) or rec.level or 1,
    className = className or classFile or rec.class or "",
    classFile = classFile or rec.class or "",
    raceName = raceName or raceFile or rec.race or "",
    faction = faction or "",
    guild = guildName or "",
    title = titleText or "",
    equipment = equipment,
    talents = talents,
    stats = stats,
    professions = professions,
    -- Preserve fields populated by LiteForgeCompanion_Armory (never wipe on logout/gear swap!)
    reputations = prevArmory and prevArmory.reputations or nil,
    pvp = prevArmory and prevArmory.pvp or nil,
    recipes = prevArmory and prevArmory.recipes or nil,
  }
  return true
end

function Core.ensureDB()
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = {}
  end
  if type(LiteForgeCompanionDB.characters) ~= "table" then
    LiteForgeCompanionDB.characters = {}
  end
  if type(LiteForgeCompanionDB.disabledModules) ~= "table" then
    LiteForgeCompanionDB.disabledModules = {}
  end
  LiteForgeCompanionDB.schemaVersion = 3
  return LiteForgeCompanionDB
end

function Core.ensureCharacterRecord()
  local key, name, realm = Core.getCharKey()
  if not key then
    return nil, nil, nil
  end
  local db = Core.ensureDB()
  local now = (time and time()) or 0
  Core.sanitizeAllSavedCooldowns(now)

  local rec = db.characters[key]
  if type(rec) ~= "table" then
    rec = { cooldowns = {} }
    db.characters[key] = rec
  end
  local guid = nil
  if UnitGUID then
    local okG, g = pcall(UnitGUID, "player")
    if okG and Core.isSafeString(g) and g ~= "" then
      guid = g
    end
  end
  -- Clean up legacy duplicate keys for the same character (e.g. empty/Unknown realm or same GUID)
  for otherKey, otherRec in pairs(db.characters) do
    if otherKey ~= key and type(otherRec) == "table" then
      local sameGuid = guid and type(otherRec.guid) == "string" and otherRec.guid == guid
      local legacyGhost = otherRec.name == name
        and (otherRec.realm == nil or otherRec.realm == "" or string.lower(tostring(otherRec.realm)) == "unknown")
      if sameGuid or legacyGhost then
        db.characters[otherKey] = nil
      end
    end
  end
  rec.name = name
  rec.realm = realm
  if guid then rec.guid = guid end
  rec.lastSeen = now
  if type(rec.cooldowns) ~= "table" then rec.cooldowns = {} end
  if type(rec.quests) ~= "table" then rec.quests = { completedCsv = "", active = {} } end
  if type(rec.guide) ~= "table" then rec.guide = { progress = {}, stepNotes = {}, history = {}, hud = {} } end
  if type(rec.guide.progress) ~= "table" then rec.guide.progress = {} end
  if type(rec.guide.stepNotes) ~= "table" then rec.guide.stepNotes = {} end
  if type(rec.guide.history) ~= "table" then rec.guide.history = {} end
  if type(rec.guide.hud) ~= "table" then rec.guide.hud = {} end
  if rec.guide.hud.autoSync == nil then rec.guide.hud.autoSync = true end

  updateCharacterTelemetry(rec)
  for i = 1, #recordHooks do
    pcall(recordHooks[i], key, name, rec)
  end

  return rec, now, key
end

-- ============================================================================
-- Shared UI Primitives
-- ============================================================================

function Core.setSolidTex(tex, r, g, b, a)
  if tex.SetColorTexture then
    tex:SetColorTexture(r, g, b, a or 1)
  else
    tex:SetTexture(r, g, b, a or 1)
  end
end

function Core.makeBorderedBox(parent, bgR, bgG, bgB, bgA, brR, brG, brB, brA)
  local box = CreateFrame("Frame", nil, parent)
  local bg = box:CreateTexture(nil, "BACKGROUND")
  bg:SetAllPoints()
  Core.setSolidTex(bg, bgR, bgG, bgB, bgA)
  box.bg = bg

  local top = box:CreateTexture(nil, "BORDER")
  top:SetPoint("TOPLEFT", 0, 0); top:SetPoint("TOPRIGHT", 0, 0); top:SetHeight(1)
  Core.setSolidTex(top, brR, brG, brB, brA)

  local bot = box:CreateTexture(nil, "BORDER")
  bot:SetPoint("BOTTOMLEFT", 0, 0); bot:SetPoint("BOTTOMRIGHT", 0, 0); bot:SetHeight(1)
  Core.setSolidTex(bot, brR, brG, brB, brA)

  local left = box:CreateTexture(nil, "BORDER")
  left:SetPoint("TOPLEFT", 0, 0); left:SetPoint("BOTTOMLEFT", 0, 0); left:SetWidth(1)
  Core.setSolidTex(left, brR, brG, brB, brA)

  local right = box:CreateTexture(nil, "BORDER")
  right:SetPoint("TOPRIGHT", 0, 0); right:SetPoint("BOTTOMRIGHT", 0, 0); right:SetWidth(1)
  Core.setSolidTex(right, brR, brG, brB, brA)

  return box
end

-- ============================================================================
-- Child Addon Registry & BigWigs-Style Module Manager
-- ============================================================================

local function getChildDef(keyOrAddon)
  local q = string.lower(tostring(keyOrAddon or ""))
  for _, def in ipairs(Core.CHILD_DEFS) do
    if def.key == q or string.lower(def.addonName) == q then
      return def
    end
  end
  return nil
end

local function isWowAddonEnabledState(addonName)
  if C_AddOns and C_AddOns.GetAddOnEnableState then
    local playerName = UnitName and UnitName("player")
    local ok, st = pcall(C_AddOns.GetAddOnEnableState, addonName, playerName)
    if ok and type(st) == "number" then
      return st > 0
    end
  end
  if GetAddOnEnableState then
    local playerName = UnitName and UnitName("player")
    local ok, st = pcall(GetAddOnEnableState, playerName, addonName)
    if ok and type(st) == "number" then
      return st > 0
    end
  end
  if C_AddOns and C_AddOns.IsAddOnLoaded then
    local ok, loaded = pcall(C_AddOns.IsAddOnLoaded, addonName)
    if ok and loaded then return true end
  elseif IsAddOnLoaded then
    local ok, loaded = pcall(IsAddOnLoaded, addonName)
    if ok and loaded then return true end
  end
  return true
end

local function isWowAddonLoaded(addonName)
  if C_AddOns and C_AddOns.IsAddOnLoaded then
    local ok, loaded = pcall(C_AddOns.IsAddOnLoaded, addonName)
    if ok then return not not loaded end
  end
  if IsAddOnLoaded then
    local ok, loaded = pcall(IsAddOnLoaded, addonName)
    if ok then return not not loaded end
  end
  return Core.modules_by_addon and Core.modules_by_addon[addonName] ~= nil or false
end

function Core.registerModule(key, api)
  local def = getChildDef(key)
  Core.modules[key] = api or {}
  Core.modules_by_addon = Core.modules_by_addon or {}
  if def then
    Core.modules_by_addon[def.addonName] = Core.modules[key]
  end
end

function Core.isModuleActive(key)
  local db = Core.ensureDB()
  if db.disabledModules and db.disabledModules[key] then
    return false
  end
  return true
end

function Core.setModuleEnabled(key, enabled)
  local def = getChildDef(key)
  if not def then return false end
  local db = Core.ensureDB()
  local playerName = UnitName and UnitName("player")

  if enabled then
    db.disabledModules[def.key] = nil
    if C_AddOns and C_AddOns.EnableAddOn then
      pcall(C_AddOns.EnableAddOn, def.addonName, playerName)
    elseif EnableAddOn then
      pcall(EnableAddOn, def.addonName, playerName)
    end
    if not isWowAddonLoaded(def.addonName) then
      if C_AddOns and C_AddOns.LoadAddOn then
        pcall(C_AddOns.LoadAddOn, def.addonName)
      elseif LoadAddOn then
        pcall(LoadAddOn, def.addonName)
      end
    end
    local mod = Core.modules[def.key]
    if mod and type(mod.onEnable) == "function" then
      pcall(mod.onEnable)
    end
    print(string.format("|cFFD4A853LiteForge Companion:|r Enabled child addon |c%s%s|r.", def.color, def.title))
  else
    db.disabledModules[def.key] = true
    if C_AddOns and C_AddOns.DisableAddOn then
      pcall(C_AddOns.DisableAddOn, def.addonName, playerName)
    elseif DisableAddOn then
      pcall(DisableAddOn, def.addonName, playerName)
    end
    local mod = Core.modules[def.key]
    if mod and type(mod.onDisable) == "function" then
      pcall(mod.onDisable)
    end
    print(string.format("|cFFD4A853LiteForge Companion:|r Disabled child addon |c%s%s|r (active hooks paused immediately; /reload to unload memory).", def.color, def.title))
  end
  if Core.refreshModulesWindow then
    pcall(Core.refreshModulesWindow)
  end
  return true
end

-- In-Game Modules Manager Window (/lc modules or Right-Click Minimap Button)
local modulesWin = nil

function Core.refreshModulesWindow()
  if not modulesWin or not modulesWin.rows then return end
  for i, def in ipairs(Core.CHILD_DEFS) do
    local row = modulesWin.rows[i]
    if row then
      local addonEnabled = isWowAddonEnabledState(def.addonName)
      local active = Core.isModuleActive(def.key) and addonEnabled
      local loaded = (Core.modules[def.key] ~= nil) or isWowAddonLoaded(def.addonName)
      local statusTxt
      if active and loaded then
        statusTxt = "|cFF34D399Active|r"
      elseif active and not loaded then
        statusTxt = "|cFFFBBF24Enabled (/reload to load)|r"
      elseif not active and loaded then
        statusTxt = "|cFFF87171Paused (/reload to unload)|r"
      else
        statusTxt = "|cFF94A3B8Disabled|r"
      end
      row.statusFs:SetText(statusTxt)
      row.toggleBtn.txt:SetText(active and "|cFFFCA5A5Disable|r" or "|cFF86EFACEnable|r")
      row.toggleBtn:SetScript("OnClick", function()
        Core.setModuleEnabled(def.key, not active)
      end)
    end
  end
end

function Core.toggleModulesWindow()
  if not CreateFrame or not UIParent then return end
  if not modulesWin then
    local w = Core.makeBorderedBox(UIParent, 0.06, 0.07, 0.10, 0.96, 0.83, 0.66, 0.33, 0.70)
    w:SetSize(380, 266)
    w:SetPoint("CENTER", UIParent, "CENTER", 0, 40)
    w:SetFrameStrata("DIALOG")
    w:EnableMouse(true)
    w:SetMovable(true)
    w:RegisterForDrag("LeftButton")
    w:SetScript("OnDragStart", function(self) self:StartMoving() end)
    w:SetScript("OnDragStop", function(self) self:StopMovingOrSizing() end)

    local hdr = Core.makeBorderedBox(w, 0.10, 0.11, 0.16, 0.98, 0.83, 0.66, 0.33, 0.35)
    hdr:SetPoint("TOPLEFT", 1, -1)
    hdr:SetPoint("TOPRIGHT", -1, -1)
    hdr:SetHeight(32)

    local title = hdr:CreateFontString(nil, "OVERLAY", "GameFontNormal")
    title:SetPoint("LEFT", 10, 0)
    title:SetText("|cFFD4A853LiteForge|r Companion — Child Addons")

    local closeBtn = CreateFrame("Button", nil, hdr)
    closeBtn:SetSize(22, 22)
    closeBtn:SetPoint("RIGHT", -6, 0)
    local closeFs = closeBtn:CreateFontString(nil, "OVERLAY", "GameFontNormal")
    closeFs:SetPoint("CENTER", 0, 0)
    closeFs:SetText("|cFF94A3BCx|r")
    closeBtn:SetScript("OnClick", function() w:Hide() end)

    w.rows = {}
    local y = -42
    for i, def in ipairs(Core.CHILD_DEFS) do
      local card = Core.makeBorderedBox(w, 0.09, 0.10, 0.14, 0.92, 0.25, 0.28, 0.36, 0.55)
      card:SetPoint("TOPLEFT", 10, y)
      card:SetPoint("TOPRIGHT", -10, y)
      card:SetHeight(56)

      local nameFs = card:CreateFontString(nil, "OVERLAY", "GameFontNormal")
      nameFs:SetPoint("TOPLEFT", 9, -8)
      nameFs:SetText(string.format("|c%s%s|r", def.color, def.title))

      local statusFs = card:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
      statusFs:SetPoint("LEFT", nameFs, "RIGHT", 8, 0)
      card.statusFs = statusFs

      local descFs = card:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
      descFs:SetPoint("TOPLEFT", 9, -26)
      descFs:SetPoint("RIGHT", -84, 0)
      descFs:SetJustifyH("LEFT")
      descFs:SetText("|cFF94A3B8" .. def.desc .. "|r")

      local btn = Core.makeBorderedBox(card, 0.14, 0.16, 0.22, 0.95, 0.83, 0.66, 0.33, 0.45)
      local clickBtn = CreateFrame("Button", nil, card)
      clickBtn:SetSize(66, 24)
      clickBtn:SetPoint("RIGHT", -8, 0)
      btn:SetAllPoints(clickBtn)
      local bTxt = btn:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall")
      bTxt:SetPoint("CENTER", 0, 0)
      clickBtn.txt = bTxt
      card.toggleBtn = clickBtn

      w.rows[i] = card
      y = y - 62
    end

    local reloadBox = Core.makeBorderedBox(w, 0.14, 0.15, 0.20, 0.95, 0.83, 0.66, 0.33, 0.50)
    local reloadBtn = CreateFrame("Button", nil, w)
    reloadBtn:SetSize(116, 24)
    reloadBtn:SetPoint("BOTTOMRIGHT", -10, 10)
    reloadBox:SetAllPoints(reloadBtn)
    local rTxt = reloadBox:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall")
    rTxt:SetPoint("CENTER", 0, 0)
    rTxt:SetText("|cFFD4A853Reload UI|r")
    reloadBtn:SetScript("OnClick", function()
      if ReloadUI then ReloadUI() end
    end)

    local footFs = w:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    footFs:SetPoint("BOTTOMLEFT", 12, 16)
    footFs:SetText("|cFF94A3B8Tip: /lc modules  •  /lc guide|r")

    modulesWin = w
    Core.refreshModulesWindow()
    w:Show()
    return
  end

  if modulesWin:IsShown() then
    modulesWin:Hide()
  else
    Core.refreshModulesWindow()
    modulesWin:Show()
  end
end

-- ============================================================================
-- Minimap Button & Unified /lc Slash Commands
-- ============================================================================

local minimapBtn = nil
function Core.updateMinimapButtonPos()
  if not minimapBtn or not Minimap then return end
  local angle = (type(LiteForgeCompanionDB) == "table" and tonumber(LiteForgeCompanionDB.minimapAngle)) or 215
  local rad = math.rad(angle)
  local r = ((Minimap:GetWidth() or 140) / 2) + 6
  minimapBtn:ClearAllPoints()
  minimapBtn:SetPoint("CENTER", Minimap, "CENTER", math.cos(rad) * r, math.sin(rad) * r)
end

function Core.createMinimapButton()
  if minimapBtn or not Minimap then return end
  local b = CreateFrame("Button", "LiteForgeMinimapButton", Minimap)
  b:SetSize(26, 26)
  b:SetFrameStrata("MEDIUM")
  b:SetFrameLevel(8)
  b:RegisterForClicks("LeftButtonUp", "RightButtonUp")
  b:RegisterForDrag("LeftButton")

  local bg = b:CreateTexture(nil, "BACKGROUND")
  bg:SetAllPoints()
  Core.setSolidTex(bg, 0.08, 0.09, 0.13, 0.95)

  local br = Core.makeBorderedBox(b, 0.08, 0.09, 0.13, 0.95, 0.83, 0.66, 0.33, 0.85)
  br:SetAllPoints()
  br:EnableMouse(false)

  local txt = br:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall")
  txt:SetPoint("CENTER", 0, 0)
  txt:SetText("|cFFD4A853LF|r")

  b:SetScript("OnDragStart", function(self)
    self:SetScript("OnUpdate", function()
      local mx, my = Minimap:GetCenter()
      local cx, cy = GetCursorPosition()
      local scale = Minimap:GetEffectiveScale() or 1
      cx, cy = cx / scale, cy / scale
      local deg = math.deg(atan2(cy - my, cx - mx))
      if type(LiteForgeCompanionDB) == "table" then
        LiteForgeCompanionDB.minimapAngle = deg
      end
      Core.updateMinimapButtonPos()
    end)
  end)
  b:SetScript("OnDragStop", function(self)
    self:SetScript("OnUpdate", nil)
  end)

  b:SetScript("OnClick", function(_, button)
    if IsShiftKeyDown and IsShiftKeyDown() then
      local cdMod = Core.modules.cooldowns
      local gMod = Core.modules.guide
      if cdMod and cdMod.scan and Core.isModuleActive("cooldowns") then pcall(cdMod.scan) end
      local n = 0
      if gMod and gMod.sync and Core.isModuleActive("guide") then
        local ok, res = pcall(gMod.sync, true)
        if ok and type(res) == "number" then n = res end
      end
      print(string.format("|cFFD4A853LiteForge Companion:|r Synced active modules (%d guide step%s updated).", n, n == 1 and "" or "s"))
      return
    end
    if button == "RightButton" then
      Core.toggleModulesWindow()
    else
      local gMod = Core.modules.guide
      if gMod and gMod.toggleHUD and Core.isModuleActive("guide") then
        gMod.toggleHUD()
      else
        Core.toggleModulesWindow()
      end
    end
  end)

  b:SetScript("OnEnter", function(self)
    if not GameTooltip then return end
    GameTooltip:SetOwner(self, "ANCHOR_LEFT")
    GameTooltip:AddLine("|cFFD4A853LiteForge|r Companion")
    GameTooltip:AddLine("Left-Click: Toggle Leveling Guide HUD", 0.85, 0.88, 0.95)
    GameTooltip:AddLine("Right-Click: Manage Child Addons (Modules)", 0.85, 0.88, 0.95)
    GameTooltip:AddLine("Shift-Click: Sync Quests & Cooldowns", 0.85, 0.88, 0.95)
    GameTooltip:AddLine("Drag: Move around minimap", 0.60, 0.64, 0.72)
    GameTooltip:Show()
  end)
  b:SetScript("OnLeave", function()
    if GameTooltip then GameTooltip:Hide() end
  end)

  minimapBtn = b
  Core.updateMinimapButtonPos()
end

local coreFrame = CreateFrame("Frame")
local armoryDelayRemaining = nil

local function scheduleArmoryCapture(delaySec)
  armoryDelayRemaining = delaySec or 3.5
  coreFrame:SetScript("OnUpdate", function(_, elapsed)
    if not armoryDelayRemaining then
      coreFrame:SetScript("OnUpdate", nil)
      return
    end
    armoryDelayRemaining = armoryDelayRemaining - (tonumber(elapsed) or 0.05)
    if armoryDelayRemaining <= 0 then
      armoryDelayRemaining = nil
      coreFrame:SetScript("OnUpdate", nil)
      pcall(Core.captureArmorySnapshot, true)
    end
  end)
end

pcall(function() coreFrame:RegisterEvent("PLAYER_LOGIN") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_ENTERING_WORLD") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_EQUIPMENT_CHANGED") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_LEVEL_UP") end)
pcall(function() coreFrame:RegisterEvent("CHARACTER_POINTS_CHANGED") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_TALENT_UPDATE") end)
pcall(function() coreFrame:RegisterEvent("TRAIT_CONFIG_UPDATED") end)
pcall(function() coreFrame:RegisterEvent("ACTIVE_COMBAT_CONFIG_CHANGED") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_REGEN_ENABLED") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_LOGOUT") end)
coreFrame:SetScript("OnEvent", function(_, event)
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    Core.ensureCharacterRecord()
    Core.createMinimapButton()
    scheduleArmoryCapture(4.0)
  elseif event == "PLAYER_LOGOUT" then
    pcall(Core.captureArmorySnapshot, true)
  elseif event == "PLAYER_EQUIPMENT_CHANGED"
    or event == "PLAYER_LEVEL_UP"
    or event == "CHARACTER_POINTS_CHANGED"
    or event == "PLAYER_TALENT_UPDATE"
    or event == "TRAIT_CONFIG_UPDATED"
    or event == "ACTIVE_COMBAT_CONFIG_CHANGED"
  then
    scheduleArmoryCapture(1.5)
  elseif event == "PLAYER_REGEN_ENABLED" and armoryDelayRemaining then
    scheduleArmoryCapture(1.0)
  end
end)

SLASH_LITEFORGECOMPANION1 = "/lc"
SLASH_LITEFORGECOMPANION2 = "/lfcd"
SLASH_LITEFORGECOMPANION3 = "/liteforge"
SLASH_LITEFORGECOMPANION4 = "/lfguide"
SlashCmdList["LITEFORGECOMPANION"] = function(msg)
  local raw = string.lower(string.match(tostring(msg or ""), "^%s*(.-)%s*$") or "")
  local cmd, rest = string.match(raw, "^(%S+)%s*(.*)$")
  cmd = cmd or ""

  if cmd == "modules" or cmd == "addons" or cmd == "config" or cmd == "options" then
    Core.toggleModulesWindow()
    return
  elseif cmd == "enable" and rest ~= "" then
    if not Core.setModuleEnabled(rest, true) then
      print("|cFFD4A853LiteForge Companion:|r Unknown module '" .. rest .. "'. Available: cooldowns, guide, codex")
    end
    return
  elseif cmd == "disable" and rest ~= "" then
    if not Core.setModuleEnabled(rest, false) then
      print("|cFFD4A853LiteForge Companion:|r Unknown module '" .. rest .. "'. Available: cooldowns, guide, codex")
    end
    return
  elseif cmd == "guide" or cmd == "hud" or cmd == "toggle" then
    local gMod = Core.modules.guide
    if gMod and gMod.toggleHUD and Core.isModuleActive("guide") then
      gMod.toggleHUD()
    else
      print("|cFFD4A853LiteForge Companion:|r Leveling Guide module is disabled. Type |cFFD4A853/lc enable guide|r or |cFFD4A853/lc modules|r.")
    end
    return
  elseif cmd == "sync" then
    local gMod = Core.modules.guide
    if gMod and gMod.sync and Core.isModuleActive("guide") then
      local n = gMod.sync(true) or 0
      print(string.format("|cFFD4A853LiteForge Guide:|r Synced quest history (%d step%s updated).", n, n == 1 and "" or "s"))
    end
    return
  elseif cmd == "catchup" then
    local gMod = Core.modules.guide
    if gMod and gMod.catchup and Core.isModuleActive("guide") then
      gMod.catchup()
    end
    return
  elseif cmd == "reset" or cmd == "resetpos" then
    local gMod = Core.modules.guide
    if gMod and gMod.resetPos and Core.isModuleActive("guide") then
      gMod.resetPos()
    end
    return
  elseif cmd == "armory" then
    local ok = Core.captureArmorySnapshot(true)
    if ok then
      print("|cFFD4A853LiteForge Companion:|r Captured character Armory snapshot (gear, talents, stats & professions).")
    else
      print("|cFFD4A853LiteForge Companion:|r Unable to capture Armory snapshot during combat.")
    end
    return
  elseif cmd == "clear" or cmd == "resetcd" then
    local rec = Core.ensureCharacterRecord()
    if rec then
      rec.cooldowns = {}
      local cdMod = Core.modules.cooldowns
      if cdMod and cdMod.scanKnown and Core.isModuleActive("cooldowns") then
        pcall(cdMod.scanKnown)
      end
      print("|cFFD4A853LiteForge Companion:|r Cleared and re-scanned tradeskill cooldowns for " .. tostring(rec.name or "player") .. ".")
    end
    return
  elseif cmd == "codex" or cmd == "scan" then
    local cxMod = Core.modules.codex
    if cxMod and cxMod.scanAndReport and Core.isModuleActive("codex") then
      cxMod.scanAndReport()
    else
      print("|cFFD4A853LiteForge Companion:|r Codex Collector module is disabled. Type |cFFD4A853/lc enable codex|r.")
    end
    return
  end

  local cdMod = Core.modules.cooldowns
  local gMod = Core.modules.guide
  pcall(Core.captureArmorySnapshot, false)
  if cdMod and cdMod.scan and Core.isModuleActive("cooldowns") then pcall(cdMod.scan) end
  if gMod and gMod.sync and Core.isModuleActive("guide") then pcall(gMod.sync, false) end

  local key = Core.getCharKey()
  local rec = key and LiteForgeCompanionDB and LiteForgeCompanionDB.characters and LiteForgeCompanionDB.characters[key]
  local count = 0
  local names = {}
  if rec and type(rec.cooldowns) == "table" then
    for _, cd in pairs(rec.cooldowns) do
      count = count + 1
      table.insert(names, cd.name or "?")
    end
  end
  local playerName = (UnitName and UnitName("player")) or "Unknown"
  if count > 0 then
    print("|cFFD4A853LiteForge Companion:|r Tracked " .. tostring(count) .. " cooldown(s) for " .. playerName .. ": " .. table.concat(names, ", ") .. " (|cFFD4A853/lc modules|r to manage child addons).")
  else
    print("|cFFD4A853LiteForge Companion:|r Loaded for " .. playerName .. " — type |cFFD4A853/lc modules|r to manage child addons or |cFFD4A853/lc guide|r to toggle the Leveling Guide HUD.")
  end
end
