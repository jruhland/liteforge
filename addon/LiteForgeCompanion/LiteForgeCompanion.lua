-- LiteForge Companion: Ultra-lightweight cross-flavor tradeskill cooldown exporter.
-- Works on Retail (Midnight / TWW), Classic (MoP / Cata / TBC Anniversary / Era), and WoW Forever.
-- Records any tradeskill cooldown >= 1 hour into SavedVariables/LiteForgeCompanion.lua
-- so LiteForge can display live countdowns across all characters without launching WoW.

local ADDON_NAME = ...
local MIN_COOLDOWN_SECONDS = 3600 -- Track long cooldowns (>= 1 hour)

-- Known item/spell long cooldowns tracked even when currently READY (not on cooldown)
-- Format: { id = spellId or itemId, isItem = bool, name = fallbackName, profession = string }
local KNOWN_COOLDOWNS = {
  -- Classic / Era / Forever / TBC
  { id = 15846, isItem = true,  name = "Salt Shaker",               profession = "Leatherworking" },
  { id = 18560, isItem = false, name = "Mooncloth",                 profession = "Tailoring" },
  { id = 26751, isItem = false, name = "Primal Mooncloth",          profession = "Tailoring" },
  { id = 31373, isItem = false, name = "Spellcloth",                profession = "Tailoring" },
  { id = 36686, isItem = false, name = "Shadowcloth",               profession = "Tailoring" },
  { id = 17187, isItem = false, name = "Transmute: Arcanite",       profession = "Alchemy" },
  { id = 11479, isItem = false, name = "Transmute: Iron to Gold",   profession = "Alchemy" },
  { id = 11480, isItem = false, name = "Transmute: Mithril to Truesilver", profession = "Alchemy" },
  { id = 17559, isItem = false, name = "Transmute: Air to Fire",    profession = "Alchemy" },
  { id = 17560, isItem = false, name = "Transmute: Fire to Earth",  profession = "Alchemy" },
  { id = 17561, isItem = false, name = "Transmute: Earth to Water", profession = "Alchemy" },
  { id = 17562, isItem = false, name = "Transmute: Water to Air",   profession = "Alchemy" },
  { id = 17563, isItem = false, name = "Transmute: Undeath to Water", profession = "Alchemy" },
  { id = 17564, isItem = false, name = "Transmute: Water to Undeath", profession = "Alchemy" },
  { id = 17565, isItem = false, name = "Transmute: Life to Earth",  profession = "Alchemy" },
  { id = 17566, isItem = false, name = "Transmute: Earth to Life",  profession = "Alchemy" },
  { id = 25146, isItem = false, name = "Transmute: Elemental Fire", profession = "Alchemy" },
  { id = 28566, isItem = false, name = "Transmute: Primal Air to Fire", profession = "Alchemy" },
  { id = 29688, isItem = false, name = "Transmute: Primal Might",   profession = "Alchemy" },
  -- Wrath / Cata / MoP Classic
  { id = 56005, isItem = false, name = "Glacial Bag / Ebonweave",   profession = "Tailoring" },
  { id = 75141, isItem = false, name = "Dream of Skywall",          profession = "Tailoring" },
  { id = 125557, isItem = false, name = "Imperial Silk",            profession = "Tailoring" },
  { id = 138646, isItem = false, name = "Lightning Steel Ingot",    profession = "Blacksmithing" },
  { id = 139176, isItem = false, name = "Jard's Peculiar Energy Source", profession = "Engineering" },
  { id = 114780, isItem = false, name = "Transmute: Living Steel",  profession = "Alchemy" },
  { id = 112996, isItem = false, name = "Scroll of Wisdom",         profession = "Inscription" },
  { id = 140050, isItem = false, name = "Serpent's Heart",          profession = "Jewelcrafting" },
  { id = 116499, isItem = false, name = "Sha Crystal",              profession = "Enchanting" },
  { id = 142976, isItem = false, name = "Hardened Magnificent Hide", profession = "Leatherworking" },
}

local function isNotableCooldownRecipe(name)
  if not name then return false end
  local lower = string.lower(name)
  return string.find(lower, "^transmute:") ~= nil
    or lower == "mooncloth"
    or lower == "primal mooncloth"
    or lower == "spellcloth"
    or lower == "shadowcloth"
    or lower == "imperial silk"
    or lower == "lightning steel ingot"
    or lower == "scroll of wisdom"
    or lower == "serpent's heart"
    or lower == "jard's peculiar energy source"
    or lower == "hardened magnificent hide"
end

local function getCharKey()
  local name = UnitName("player") or "Unknown"
  local realm = GetRealmName() or "Unknown"
  return realm .. " - " .. name, name, realm
end

local function ensureCharacterRecord()
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = {}
  end
  if type(LiteForgeCompanionDB.characters) ~= "table" then
    LiteForgeCompanionDB.characters = {}
  end
  LiteForgeCompanionDB.schemaVersion = 1

  local key, name, realm = getCharKey()
  local _, classFile = UnitClass("player")
  local level = UnitLevel("player") or 0
  local now = time()

  local rec = LiteForgeCompanionDB.characters[key]
  if type(rec) ~= "table" then
    rec = { cooldowns = {} }
    LiteForgeCompanionDB.characters[key] = rec
  end
  rec.name = name
  rec.realm = realm
  rec.class = classFile or "UNKNOWN"
  rec.level = level
  rec.lastSeen = now
  if type(rec.cooldowns) ~= "table" then
    rec.cooldowns = {}
  end
  return rec, now
end

local function recordCooldown(rec, now, key, name, profession, remainingSec, allowReady)
  local rem = (remainingSec and remainingSec > 0) and remainingSec or 0
  if rem <= 0 and not allowReady then
    return
  end
  if not allowReady and rem < MIN_COOLDOWN_SECONDS then
    return
  end
  local label = tostring(name or key)
  local lowerLabel = string.lower(label)
  local normKey = "cd:" .. lowerLabel
  local readyAt = math.floor(now + rem)

  -- Remove any legacy/duplicate keys with the same cooldown name (e.g. "spell:17187" vs "classic:Alchemy:Transmute: Arcanite")
  for k, v in pairs(rec.cooldowns) do
    if k ~= normKey and type(v) == "table" and type(v.name) == "string" and string.lower(v.name) == lowerLabel then
      if type(v.readyAt) == "number" and v.readyAt > readyAt then
        readyAt = v.readyAt
      end
      rec.cooldowns[k] = nil
    end
  end

  local existing = rec.cooldowns[normKey]
  if type(existing) == "table" and type(existing.readyAt) == "number" and rem == 0 and existing.readyAt > now then
    -- Don't overwrite an active cooldown with a stale 0s ready scan
    readyAt = existing.readyAt
  end

  rec.cooldowns[normKey] = {
    name = label,
    profession = tostring(profession or "Trade Skill"),
    readyAt = readyAt,
  }
end

local function pruneIfEmpty(charKey)
  if type(LiteForgeCompanionDB) ~= "table" or type(LiteForgeCompanionDB.characters) ~= "table" then
    return
  end
  local rec = LiteForgeCompanionDB.characters[charKey]
  if type(rec) == "table" and type(rec.cooldowns) == "table" and next(rec.cooldowns) == nil then
    LiteForgeCompanionDB.characters[charKey] = nil
  end
end

-- Modern Retail / DF / TWW / Midnight API (C_TradeSkillUI)
-- ONLY called when a profession window is actually open.
local function scanModernTradeSkill(rec, now)
  if not (C_TradeSkillUI and C_TradeSkillUI.GetAllRecipeIDs and C_TradeSkillUI.GetRecipeCooldown) then
    return false
  end
  if C_TradeSkillUI.IsTradeSkillReady and not C_TradeSkillUI.IsTradeSkillReady() then
    return false
  end
  local recipeIDs = C_TradeSkillUI.GetAllRecipeIDs()
  if type(recipeIDs) ~= "table" or #recipeIDs == 0 then
    return false
  end

  local profName = "Trade Skill"
  if C_TradeSkillUI.GetBaseProfessionInfo then
    local info = C_TradeSkillUI.GetBaseProfessionInfo()
    if info and info.professionName and info.professionName ~= "" then
      profName = info.professionName
    end
  elseif C_TradeSkillUI.GetTradeSkillLine then
    local _, lineName = C_TradeSkillUI.GetTradeSkillLine()
    if lineName and lineName ~= "" then
      profName = lineName
    end
  end

  for _, recipeID in ipairs(recipeIDs) do
    local cd, isDayCooldown, charges, maxCharges = C_TradeSkillUI.GetRecipeCooldown(recipeID)
    if cd and cd > 0 and (cd >= MIN_COOLDOWN_SECONDS or isDayCooldown) then
      local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
      local rName = (rInfo and rInfo.name) or ("Recipe #" .. tostring(recipeID))
      recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, false)
    elseif charges and maxCharges and maxCharges > 1 and charges < maxCharges and cd and cd >= MIN_COOLDOWN_SECONDS then
      local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
      local rName = (rInfo and rInfo.name) or ("Recipe #" .. tostring(recipeID))
      recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, false)
    end
  end
  return true
end

-- Classic / MoP / TBC Anniversary / Era / Forever API (GetNumTradeSkills / GetTradeSkillCooldown)
local function scanClassicTradeSkill(rec, now)
  if not (GetNumTradeSkills and GetTradeSkillCooldown and GetTradeSkillInfo) then
    return false
  end
  local num = GetNumTradeSkills()
  if not num or num <= 0 then
    return false
  end

  local profName = (GetTradeSkillLine and select(1, GetTradeSkillLine())) or "Trade Skill"
  for i = 1, num do
    local skillName, skillType = GetTradeSkillInfo(i)
    if skillName and skillType ~= "header" and skillType ~= "subheader" then
      local cd = GetTradeSkillCooldown(i)
      local key = "classic:" .. profName .. ":" .. skillName
      if cd and cd >= MIN_COOLDOWN_SECONDS then
        recordCooldown(rec, now, key, skillName, profName, cd, false)
      elseif isNotableCooldownRecipe(skillName) or rec.cooldowns[key] ~= nil then
        -- Recipe is a known long-CD craft (or was previously on CD) and is now Ready!
        recordCooldown(rec, now, key, skillName, profName, 0, true)
      end
    end
  end
  return true
end

-- Direct spell / item cooldown check (works even if profession window isn't opened, and tracks Ready state too)
local function scanKnownCooldowns(rec, now)
  local uptime = GetTime()
  for _, entry in ipairs(KNOWN_COOLDOWNS) do
    local hasIt = false
    local start, duration, enabled
    if entry.isItem then
      local count = (C_Item and C_Item.GetItemCount and C_Item.GetItemCount(entry.id, true))
        or (GetItemCount and GetItemCount(entry.id, true))
        or 0
      if count > 0 then
        hasIt = true
        if C_Container and C_Container.GetItemCooldown then
          start, duration, enabled = C_Container.GetItemCooldown(entry.id)
        elseif GetItemCooldown then
          start, duration, enabled = GetItemCooldown(entry.id)
        end
      end
    else
      local known = (IsSpellKnown and IsSpellKnown(entry.id))
        or (IsPlayerSpell and IsPlayerSpell(entry.id))
      if known then
        hasIt = true
        if C_Spell and C_Spell.GetSpellCooldown then
          local info = C_Spell.GetSpellCooldown(entry.id)
          if info then
            start = info.startTime
            duration = info.duration
            enabled = info.isEnabled and 1 or 0
          end
        elseif GetSpellCooldown then
          start, duration, enabled = GetSpellCooldown(entry.id)
        end
      end
    end

    if hasIt then
      local remaining = 0
      if start and start > 0 and duration and duration >= MIN_COOLDOWN_SECONDS and enabled ~= 0 then
        remaining = math.max(0, (start + duration) - uptime)
      end
      local label = entry.name
      if not entry.isItem then
        if C_Spell and C_Spell.GetSpellName then
          label = C_Spell.GetSpellName(entry.id) or label
        elseif GetSpellInfo then
          label = GetSpellInfo(entry.id) or label
        end
      end
      recordCooldown(
        rec,
        now,
        (entry.isItem and "item:" or "spell:") .. tostring(entry.id),
        label,
        entry.profession,
        remaining,
        true
      )
    end
  end
end

local function scanOpenTradeSkill()
  local rec, now = ensureCharacterRecord()
  if not scanModernTradeSkill(rec, now) then
    scanClassicTradeSkill(rec, now)
  end
  scanKnownCooldowns(rec, now)
  pruneIfEmpty(getCharKey())
end

local function scanKnownOnly()
  local rec, ts = ensureCharacterRecord()
  scanKnownCooldowns(rec, ts)
  pruneIfEmpty(getCharKey())
end

local pendingTimer = false
local function scheduleTradeSkillScan()
  pcall(scanOpenTradeSkill)
  if C_Timer and C_Timer.After and not pendingTimer then
    pendingTimer = true
    C_Timer.After(0.3, function()
      pendingTimer = false
      pcall(scanOpenTradeSkill)
    end)
  end
end

local frame = CreateFrame("Frame")
for _, ev in ipairs({
  "PLAYER_LOGIN",
  "TRADE_SKILL_SHOW",
  "TRADE_SKILL_UPDATE",
  "TRADE_SKILL_LIST_UPDATE",
  "CRAFT_SHOW",
  "CRAFT_UPDATE",
}) do
  pcall(function()
    frame:RegisterEvent(ev)
  end)
end

frame:SetScript("OnEvent", function(_, event)
  if event == "PLAYER_LOGIN" then
    pcall(scanKnownOnly)
  else
    scheduleTradeSkillScan()
  end
end)

SLASH_LITEFORGECOMPANION1 = "/lc"
SLASH_LITEFORGECOMPANION2 = "/lfcd"
SLASH_LITEFORGECOMPANION3 = "/liteforge"
SlashCmdList["LITEFORGECOMPANION"] = function()
  pcall(scanOpenTradeSkill)
  local key = getCharKey()
  local rec = LiteForgeCompanionDB and LiteForgeCompanionDB.characters and LiteForgeCompanionDB.characters[key]
  local count = 0
  local names = {}
  if rec and type(rec.cooldowns) == "table" then
    for _, cd in pairs(rec.cooldowns) do
      count = count + 1
      table.insert(names, cd.name or "?")
    end
  end
  local playerName = UnitName("player") or "Unknown"
  if count > 0 then
    print("|cFF818CF8LiteForge Companion:|r Tracked " .. tostring(count) .. " cooldown(s) for " .. playerName .. ": " .. table.concat(names, ", "))
  else
    print("|cFF818CF8LiteForge Companion:|r Loaded for " .. playerName .. " (0 long tradeskill cooldowns found yet — open your profession window and run /lfcd again).")
  end
end
