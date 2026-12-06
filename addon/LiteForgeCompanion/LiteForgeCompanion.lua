-- LiteForge Companion: Ultra-lightweight cross-flavor tradeskill cooldown exporter.
-- Works on Retail (Midnight / TWW), Classic (MoP / Cata / TBC Anniversary / Era), and WoW Forever.
-- Records any tradeskill cooldown >= 1 hour into SavedVariables/LiteForgeCompanion.lua
-- so LiteForge can display live countdowns across all characters without launching WoW.

local ADDON_NAME = ...
local MIN_COOLDOWN_SECONDS = 3600 -- Track long cooldowns (>= 1 hour)

-- Known item/spell long cooldowns tracked even without opening the profession window
-- Format: { id = spellId or itemId, isItem = bool, name = fallbackName, profession = string }
local KNOWN_COOLDOWNS = {
  -- Classic / Era / Forever / TBC
  { id = 15846, isItem = true,  name = "Salt Shaker",           profession = "Leatherworking" },
  { id = 18560, isItem = false, name = "Mooncloth",             profession = "Tailoring" },
  { id = 26751, isItem = false, name = "Primal Mooncloth",      profession = "Tailoring" },
  { id = 31373, isItem = false, name = "Spellcloth",            profession = "Tailoring" },
  { id = 36686, isItem = false, name = "Shadowcloth",           profession = "Tailoring" },
  { id = 17187, isItem = false, name = "Transmute: Arcanite",   profession = "Alchemy" },
  { id = 28566, isItem = false, name = "Transmute: Primal Air to Fire", profession = "Alchemy" },
  { id = 29688, isItem = false, name = "Transmute: Primal Might", profession = "Alchemy" },
  -- Wrath / Cata / MoP Classic
  { id = 56005, isItem = false, name = "Glacial Bag / Ebonweave", profession = "Tailoring" },
  { id = 75141, isItem = false, name = "Dream of Skywall",      profession = "Tailoring" },
  { id = 125557, isItem = false, name = "Imperial Silk",        profession = "Tailoring" },
  { id = 138646, isItem = false, name = "Lightning Steel Ingot", profession = "Blacksmithing" },
  { id = 139176, isItem = false, name = "Jard's Peculiar Energy Source", profession = "Engineering" },
  { id = 114780, isItem = false, name = "Transmute: Living Steel", profession = "Alchemy" },
  { id = 112996, isItem = false, name = "Scroll of Wisdom",     profession = "Inscription" },
  { id = 140050, isItem = false, name = "Serpent's Heart",      profession = "Jewelcrafting" },
  { id = 116499, isItem = false, name = "Sha Crystal",          profession = "Enchanting" },
  { id = 142976, isItem = false, name = "Hardened Magnificent Hide", profession = "Leatherworking" },
}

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

local function recordCooldown(rec, now, key, name, profession, remainingSec, durationSec)
  if not remainingSec or remainingSec <= 0 then
    return
  end
  local dur = (durationSec and durationSec > 0) and durationSec or remainingSec
  if dur < MIN_COOLDOWN_SECONDS and remainingSec < MIN_COOLDOWN_SECONDS then
    return
  end
  rec.cooldowns[tostring(key)] = {
    name = tostring(name or key),
    profession = tostring(profession or "Trade Skill"),
    readyAt = math.floor(now + remainingSec),
    duration = math.floor(dur),
    recordedAt = now,
  }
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
      local dur = isDayCooldown and math.max(cd, 86400) or cd
      recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, dur)
    elseif charges and maxCharges and maxCharges > 1 and charges < maxCharges and cd and cd >= MIN_COOLDOWN_SECONDS then
      local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
      local rName = (rInfo and rInfo.name) or ("Recipe #" .. tostring(recipeID))
      recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, cd)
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
      if cd and cd >= MIN_COOLDOWN_SECONDS then
        recordCooldown(rec, now, "classic:" .. profName .. ":" .. skillName, skillName, profName, cd, cd)
      end
    end
  end
  return true
end

-- Direct spell / item cooldown check (works even if profession window isn't opened)
local function scanKnownCooldowns(rec, now)
  local uptime = GetTime()
  for _, entry in ipairs(KNOWN_COOLDOWNS) do
    local start, duration, enabled
    if entry.isItem then
      if C_Container and C_Container.GetItemCooldown then
        start, duration, enabled = C_Container.GetItemCooldown(entry.id)
      elseif GetItemCooldown then
        start, duration, enabled = GetItemCooldown(entry.id)
      end
    else
      local known = (IsSpellKnown and IsSpellKnown(entry.id))
        or (IsPlayerSpell and IsPlayerSpell(entry.id))
      if known then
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

    if start and start > 0 and duration and duration >= MIN_COOLDOWN_SECONDS and enabled ~= 0 then
      local remaining = (start + duration) - uptime
      if remaining > 0 then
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
          duration
        )
      end
    end
  end
end

local function scanOpenTradeSkill()
  local rec, now = ensureCharacterRecord()
  if not scanModernTradeSkill(rec, now) then
    scanClassicTradeSkill(rec, now)
  end
  scanKnownCooldowns(rec, now)
end

local lastKnownScan = 0
local function scanKnownThrottled()
  local now = GetTime and GetTime() or 0
  if now - lastKnownScan < 2 then
    return
  end
  lastKnownScan = now
  local rec, ts = ensureCharacterRecord()
  scanKnownCooldowns(rec, ts)
end

local pendingTimer = false
local function scheduleTradeSkillScan(delay)
  pcall(scanOpenTradeSkill)
  if C_Timer and C_Timer.After and not pendingTimer then
    pendingTimer = true
    C_Timer.After(delay or 0.35, function()
      pendingTimer = false
      pcall(scanOpenTradeSkill)
    end)
  end
end

local frame = CreateFrame("Frame")
frame:RegisterEvent("PLAYER_LOGIN")
frame:RegisterEvent("TRADE_SKILL_SHOW")
frame:RegisterEvent("TRADE_SKILL_UPDATE")
frame:RegisterEvent("BAG_UPDATE_COOLDOWN")
frame:RegisterEvent("UNIT_SPELLCAST_SUCCEEDED")

-- Register flavor-specific profession events safely without throwing on other flavors
for _, ev in ipairs({ "TRADE_SKILL_LIST_UPDATE", "CRAFT_SHOW", "CRAFT_UPDATE" }) do
  pcall(function()
    frame:RegisterEvent(ev)
  end)
end

frame:SetScript("OnEvent", function(_, event, unit)
  if event == "UNIT_SPELLCAST_SUCCEEDED" and unit ~= "player" then
    return
  end
  if event == "TRADE_SKILL_SHOW"
    or event == "TRADE_SKILL_UPDATE"
    or event == "TRADE_SKILL_LIST_UPDATE"
    or event == "CRAFT_SHOW"
    or event == "CRAFT_UPDATE"
  then
    scheduleTradeSkillScan(0.3)
  elseif event == "UNIT_SPELLCAST_SUCCEEDED" then
    if C_Timer and C_Timer.After then
      C_Timer.After(0.5, function()
        pcall(scanKnownThrottled)
      end)
    end
  else
    -- PLAYER_LOGIN / BAG_UPDATE_COOLDOWN: fast O(18) known-cooldown check only
    pcall(scanKnownThrottled)
  end
end)

SLASH_LITEFORGECOMPANION1 = "/lfcd"
SLASH_LITEFORGECOMPANION2 = "/liteforge"
SlashCmdList["LITEFORGECOMPANION"] = function()
  pcall(scanOpenTradeSkill)
  local rec = ensureCharacterRecord()
  local count = 0
  for _ in pairs(rec.cooldowns) do
    count = count + 1
  end
  print("|cFFD4A853LiteForge Companion:|r Tracked " .. tostring(count) .. " long tradeskill cooldown(s) for " .. rec.name .. ".")
end
