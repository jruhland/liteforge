-- LiteForge Companion: Ultra-lightweight cross-flavor tradeskill cooldown exporter.
-- Works on Retail (Midnight / TWW), Classic (MoP / Cata / TBC Anniversary / Era), and WoW Forever.
-- Records any tradeskill cooldown >= 1 hour into SavedVariables/LiteForgeCompanion.lua
-- so LiteForge can display live countdowns across all characters without launching WoW.

local ADDON_NAME = ...
local MIN_COOLDOWN_SECONDS = 3600 -- Track long cooldowns (>= 1 hour)
local MAX_COOLDOWN_SECONDS = 14 * 86400 -- 14 days max valid tradeskill cooldown
local UINT32_WRAP_SECONDS = 4294967.296 -- 2^32 ms in seconds (GetTime() uint32 underflow wrap)
local UINT32_WRAP_INT = 4294967
local GCD_MAX_SECONDS = 10 -- Ignore GCD / short cast recovery timers

-- Known item/spell long cooldowns tracked even when currently READY (not on cooldown).
-- Gated by minToc/maxToc so old-expansion recipes whose cooldowns were removed in later expansions
-- don't pollute characters on newer flavors.
local KNOWN_COOLDOWNS = {
  -- Classic Era / WoW Forever (1.x)
  { id = 15846,  isItem = true,  name = "Salt Shaker",                      profession = "Leatherworking", minToc = 10000, maxToc = 19999 },
  { id = 18560,  isItem = false, name = "Mooncloth",                        profession = "Tailoring",      minToc = 10000, maxToc = 19999 },
  { id = 17187,  isItem = false, name = "Transmute: Arcanite",              profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 11479,  isItem = false, name = "Transmute: Iron to Gold",          profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 11480,  isItem = false, name = "Transmute: Mithril to Truesilver", profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17559,  isItem = false, name = "Transmute: Air to Fire",           profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17560,  isItem = false, name = "Transmute: Fire to Earth",         profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17561,  isItem = false, name = "Transmute: Earth to Water",        profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17562,  isItem = false, name = "Transmute: Water to Air",          profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17563,  isItem = false, name = "Transmute: Undeath to Water",      profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17564,  isItem = false, name = "Transmute: Water to Undeath",      profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17565,  isItem = false, name = "Transmute: Life to Earth",         profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 17566,  isItem = false, name = "Transmute: Earth to Life",         profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  { id = 25146,  isItem = false, name = "Transmute: Elemental Fire",        profession = "Alchemy",        minToc = 10000, maxToc = 19999 },
  -- Burning Crusade (2.x)
  { id = 26751,  isItem = false, name = "Primal Mooncloth",                 profession = "Tailoring",      minToc = 20000, maxToc = 29999 },
  { id = 31373,  isItem = false, name = "Spellcloth",                       profession = "Tailoring",      minToc = 20000, maxToc = 29999 },
  { id = 36686,  isItem = false, name = "Shadowcloth",                      profession = "Tailoring",      minToc = 20000, maxToc = 29999 },
  { id = 29688,  isItem = false, name = "Transmute: Primal Might",          profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28566,  isItem = false, name = "Transmute: Primal Air to Fire",    profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28567,  isItem = false, name = "Transmute: Primal Earth to Water", profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28568,  isItem = false, name = "Transmute: Primal Fire to Earth",  profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28569,  isItem = false, name = "Transmute: Primal Water to Air",   profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28580,  isItem = false, name = "Transmute: Primal Shadow to Water",profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28581,  isItem = false, name = "Transmute: Primal Water to Shadow",profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28582,  isItem = false, name = "Transmute: Primal Mana to Fire",   profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28583,  isItem = false, name = "Transmute: Primal Fire to Mana",   profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28584,  isItem = false, name = "Transmute: Primal Life to Earth",  profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 28585,  isItem = false, name = "Transmute: Primal Earth to Life",  profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 32765,  isItem = false, name = "Transmute: Earthstorm Diamond",    profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  { id = 32766,  isItem = false, name = "Transmute: Skyfire Diamond",       profession = "Alchemy",        minToc = 20000, maxToc = 29999 },
  -- Wrath of the Lich King (3.x)
  { id = 56005,  isItem = false, name = "Glacial Bag",                      profession = "Tailoring",      minToc = 30000, maxToc = 39999 },
  { id = 56002,  isItem = false, name = "Ebonweave",                        profession = "Tailoring",      minToc = 30000, maxToc = 39999 },
  { id = 56001,  isItem = false, name = "Moonshroud",                       profession = "Tailoring",      minToc = 30000, maxToc = 39999 },
  { id = 56003,  isItem = false, name = "Spellweave",                       profession = "Tailoring",      minToc = 30000, maxToc = 39999 },
  { id = 60350,  isItem = false, name = "Transmute: Titanium",              profession = "Alchemy",        minToc = 30000, maxToc = 39999 },
  -- Cataclysm (4.x)
  { id = 75141,  isItem = false, name = "Dream of Skywall",                 profession = "Tailoring",      minToc = 40000, maxToc = 49999 },
  { id = 75142,  isItem = false, name = "Dream of Deepholm",                profession = "Tailoring",      minToc = 40000, maxToc = 49999 },
  { id = 75144,  isItem = false, name = "Dream of Hyjal",                   profession = "Tailoring",      minToc = 40000, maxToc = 49999 },
  { id = 75145,  isItem = false, name = "Dream of Ragnaros",                profession = "Tailoring",      minToc = 40000, maxToc = 49999 },
  { id = 75146,  isItem = false, name = "Dream of Azshara",                 profession = "Tailoring",      minToc = 40000, maxToc = 49999 },
  { id = 78866,  isItem = false, name = "Transmute: Living Elements",       profession = "Alchemy",        minToc = 40000, maxToc = 49999 },
  { id = 80243,  isItem = false, name = "Transmute: Truegold",              profession = "Alchemy",        minToc = 40000, maxToc = 49999 },
  -- Mists of Pandaria Classic (5.x)
  { id = 125557, isItem = false, name = "Imperial Silk",                    profession = "Tailoring",      minToc = 50000, maxToc = 59999 },
  { id = 138646, isItem = false, name = "Lightning Steel Ingot",            profession = "Blacksmithing",  minToc = 50000, maxToc = 59999 },
  { id = 143255, isItem = false, name = "Balanced Trillium Ingot",          profession = "Blacksmithing",  minToc = 50000, maxToc = 59999 },
  { id = 139176, isItem = false, name = "Jard's Peculiar Energy Source",    profession = "Engineering",    minToc = 50000, maxToc = 59999 },
  { id = 114780, isItem = false, name = "Transmute: Living Steel",          profession = "Alchemy",        minToc = 50000, maxToc = 59999 },
  { id = 112996, isItem = false, name = "Scroll of Wisdom",                 profession = "Inscription",    minToc = 50000, maxToc = 59999 },
  { id = 140050, isItem = false, name = "Serpent's Heart",                  profession = "Jewelcrafting",  minToc = 50000, maxToc = 59999 },
  { id = 116499, isItem = false, name = "Sha Crystal",                      profession = "Enchanting",     minToc = 50000, maxToc = 59999 },
  { id = 142976, isItem = false, name = "Hardened Magnificent Hide",        profession = "Leatherworking", minToc = 50000, maxToc = 59999 },
  { id = 140040, isItem = false, name = "Magnificence of Leather",          profession = "Leatherworking", minToc = 50000, maxToc = 59999 },
  { id = 140041, isItem = false, name = "Magnificence of Scales",           profession = "Leatherworking", minToc = 50000, maxToc = 59999 },
}

local KNOWN_SPELLS_BY_ID = {}
for _, entry in ipairs(KNOWN_COOLDOWNS) do
  if not entry.isItem then
    KNOWN_SPELLS_BY_ID[entry.id] = entry
  end
end

-- Spells explicitly cast by the player during this session (proves recipe knowledge even if IsSpellKnown is false)
local sessionCastSpells = {}

local function getClientTocVersion()
  if GetBuildInfo then
    local _, _, _, toc = GetBuildInfo()
    if type(toc) == "number" and toc > 0 then
      return toc
    end
  end
  return 0
end

local function isEntryApplicableForClient(entry, toc)
  if toc <= 0 then
    return true
  end
  if entry.minToc and toc < entry.minToc then
    return false
  end
  if entry.maxToc and toc > entry.maxToc then
    return false
  end
  return true
end

local function isNotableCooldownRecipe(name)
  if not name then return false end
  local lower = string.lower(name)
  local toc = getClientTocVersion()

  if toc == 0 or toc < 20000 then
    if lower == "mooncloth" or string.find(lower, "^transmute:") ~= nil then
      return true
    end
  end
  if toc == 0 or (toc >= 20000 and toc < 30000) then
    if lower == "primal mooncloth"
      or lower == "spellcloth"
      or lower == "shadowcloth"
      or lower == "transmute: primal might"
      or string.find(lower, "^transmute: primal ") ~= nil
      or lower == "transmute: earthstorm diamond"
      or lower == "transmute: skyfire diamond"
    then
      return true
    end
  end
  if toc == 0 or (toc >= 30000 and toc < 40000) then
    if lower == "glacial bag"
      or lower == "ebonweave"
      or lower == "moonshroud"
      or lower == "spellweave"
      or lower == "transmute: titanium"
    then
      return true
    end
  end
  if toc == 0 or (toc >= 40000 and toc < 50000) then
    if string.find(lower, "^dream of ") ~= nil
      or lower == "transmute: truegold"
      or lower == "transmute: living elements"
    then
      return true
    end
  end
  if toc == 0 or (toc >= 50000 and toc < 60000) then
    if lower == "imperial silk"
      or lower == "lightning steel ingot"
      or lower == "balanced trillium ingot"
      or lower == "scroll of wisdom"
      or lower == "serpent's heart"
      or lower == "jard's peculiar energy source"
      or lower == "hardened magnificent hide"
      or lower == "magnificence of leather"
      or lower == "magnificence of scales"
      or lower == "sha crystal"
      or lower == "transmute: living steel"
    then
      return true
    end
  end
  return false
end

local function getCharKey()
  local name = UnitName and UnitName("player")
  if not name or name == "" or name == "Unknown" or (UNKNOWNOBJECT and name == UNKNOWNOBJECT) then
    return nil
  end
  local realm = (GetRealmName and GetRealmName()) or "Unknown"
  if realm == "" then
    realm = "Unknown"
  end
  return realm .. " - " .. name, name, realm
end

-- Unwraps or clamps timestamps corrupted by WoW's 32-bit unsigned millisecond GetTime() wraparound (+4,294,967s).
local function sanitizeReadyAt(readyAt, refTime)
  if type(readyAt) ~= "number" or readyAt <= 0 then
    return 0
  end
  if type(refTime) == "number" and refTime > 0 and readyAt > refTime + MAX_COOLDOWN_SECONDS then
    local unwrapped = readyAt - UINT32_WRAP_INT
    if unwrapped >= refTime - (90 * 86400) and unwrapped <= refTime + MAX_COOLDOWN_SECONDS then
      return math.floor(unwrapped)
    end
    return math.floor(refTime)
  end
  return math.floor(readyAt)
end

local function sanitizeAllSavedCooldowns(now)
  if type(LiteForgeCompanionDB) ~= "table" or type(LiteForgeCompanionDB.characters) ~= "table" then
    return
  end
  for charKey, charRec in pairs(LiteForgeCompanionDB.characters) do
    if charKey == "Unknown - Unknown" or string.find(charKey, " %- Unknown$") ~= nil then
      LiteForgeCompanionDB.characters[charKey] = nil
    elseif type(charRec) == "table" and type(charRec.cooldowns) == "table" then
      local charRef = (type(charRec.lastSeen) == "number" and charRec.lastSeen > 0) and charRec.lastSeen or now
      local normalized = {}
      for k, cd in pairs(charRec.cooldowns) do
        if type(cd) == "table" and type(cd.name) == "string" and cd.name ~= "" then
          local cdRef = (type(cd.recordedAt) == "number" and cd.recordedAt > 0) and cd.recordedAt or charRef
          local cleanReady = sanitizeReadyAt(cd.readyAt, cdRef)
          if cleanReady > now + MAX_COOLDOWN_SECONDS then
            cleanReady = sanitizeReadyAt(cleanReady, now)
          end
          if cleanReady > 0 then
            local normKey = "cd:" .. string.lower(cd.name)
            local prev = normalized[normKey]
            if not prev or cleanReady > prev.readyAt then
              normalized[normKey] = {
                name = cd.name,
                profession = tostring(cd.profession or "Trade Skill"),
                readyAt = cleanReady,
                duration = (type(cd.duration) == "number" and cd.duration > 0 and cd.duration <= MAX_COOLDOWN_SECONDS) and math.floor(cd.duration) or nil,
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

local function ensureCharacterRecord()
  local key, name, realm = getCharKey()
  if not key then
    return nil, nil
  end
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = {}
  end
  if type(LiteForgeCompanionDB.characters) ~= "table" then
    LiteForgeCompanionDB.characters = {}
  end
  LiteForgeCompanionDB.schemaVersion = 2

  local now = time()
  sanitizeAllSavedCooldowns(now)

  local _, classFile = UnitClass("player")
  local level = UnitLevel("player") or 0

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

-- Computes remaining cooldown seconds from GetSpellCooldown / GetItemCooldown safely across session boundaries.
-- Handles both 32-bit unsigned millisecond underflow (+2^32/1000 s), 0xFFFFFFFF inactive sentinels, and negative startTime floats.
local function computeSpellOrItemRemaining(start, duration, enabled, uptime)
  if enabled == 0 or enabled == false then
    return 0
  end
  if type(start) ~= "number" or type(duration) ~= "number" or type(uptime) ~= "number" then
    return 0
  end
  if start == 0 or duration < MIN_COOLDOWN_SECONDS or duration > MAX_COOLDOWN_SECONDS then
    return 0
  end
  -- 0xFFFFFFFF ms (4294967.295s) is WoW's inactive timer sentinel
  if math.abs(start - 4294967.295) < 0.05 and math.abs(uptime - start) > 5 then
    return 0
  end
  -- Re-align start into the current uptime epoch across uint32 (2^32 ms) wraparounds in either direction
  -- (handles pre-boot underflow k=-1, normal/negative signed floats k=0, and >49.7-day uptimes k>=1)
  local k = math.floor((uptime + 5 - start) / UINT32_WRAP_SECONDS)
  local adjustedStart = start + (k * UINT32_WRAP_SECONDS)
  local rem = (adjustedStart + duration) - uptime
  if rem <= 0 or rem > duration + 5 or rem > MAX_COOLDOWN_SECONDS then
    return 0
  end
  return rem
end

local function recordCooldown(rec, now, key, name, profession, remainingSec, durationSec, allowReady, authoritativeReady)
  local rem = (type(remainingSec) == "number" and remainingSec > 0) and remainingSec or 0
  if rem > MAX_COOLDOWN_SECONDS then
    return
  end

  local label = tostring(name or key)
  local lowerLabel = string.lower(label)
  local normKey = "cd:" .. lowerLabel
  local existing = rec.cooldowns[normKey]
  local isAlreadyTracked = type(existing) == "table"

  if rem <= 0 and not allowReady and not isAlreadyTracked then
    return
  end
  if rem > 0 and rem < MIN_COOLDOWN_SECONDS and not allowReady and not isAlreadyTracked then
    return
  end

  local readyAt = math.floor(now + rem)

  -- Merge and remove any legacy duplicate keys with the same cooldown name
  for k, v in pairs(rec.cooldowns) do
    if k ~= normKey and type(v) == "table" and type(v.name) == "string" and string.lower(v.name) == lowerLabel then
      local cleanLegacy = sanitizeReadyAt(v.readyAt, now)
      if rem == 0 and not authoritativeReady and cleanLegacy > readyAt then
        readyAt = cleanLegacy
      end
      rec.cooldowns[k] = nil
    end
  end

  if isAlreadyTracked and type(existing.readyAt) == "number" then
    local cleanExisting = sanitizeReadyAt(existing.readyAt, now)
    if rem == 0 then
      if not authoritativeReady and cleanExisting > now then
        -- Non-authoritative 0s spell check (e.g. profession window closed & recipe CD not exposed via spellbook):
        -- keep the active valid cooldown rather than resetting it prematurely.
        readyAt = cleanExisting
      elseif cleanExisting > 0 and cleanExisting <= now then
        -- Already Ready: preserve stable Ready timestamp instead of resetting to current clock on every scan.
        readyAt = cleanExisting
      end
    end
  end

  local dur = (type(durationSec) == "number" and durationSec >= rem and durationSec <= MAX_COOLDOWN_SECONDS)
    and math.floor(durationSec)
    or (isAlreadyTracked and type(existing.duration) == "number" and existing.duration or math.floor(rem))

  rec.cooldowns[normKey] = {
    name = label,
    profession = tostring(profession or (isAlreadyTracked and existing.profession) or "Trade Skill"),
    readyAt = readyAt,
    duration = (dur and dur > 0) and dur or nil,
    recordedAt = now,
  }
end

local function pruneIfEmpty(charKey)
  if not charKey or type(LiteForgeCompanionDB) ~= "table" or type(LiteForgeCompanionDB.characters) ~= "table" then
    return
  end
  local rec = LiteForgeCompanionDB.characters[charKey]
  if type(rec) == "table" and type(rec.cooldowns) == "table" and next(rec.cooldowns) == nil then
    LiteForgeCompanionDB.characters[charKey] = nil
  end
end

local function isSpellKnownByPlayer(spellId)
  if sessionCastSpells[spellId] then
    return true
  end
  if C_SpellBook and C_SpellBook.IsSpellKnown and C_SpellBook.IsSpellKnown(spellId) then
    return true
  end
  if C_SpellBook and C_SpellBook.IsSpellInSpellBook and C_SpellBook.IsSpellInSpellBook(spellId) then
    return true
  end
  if IsSpellKnown and IsSpellKnown(spellId) then
    return true
  end
  if IsPlayerSpell and IsPlayerSpell(spellId) then
    return true
  end
  return false
end

local function resolveSpellLabel(spellId, fallback)
  if C_Spell and C_Spell.GetSpellName then
    local n = C_Spell.GetSpellName(spellId)
    if n and n ~= "" then
      return n
    end
  elseif GetSpellInfo then
    local n = GetSpellInfo(spellId)
    if n and n ~= "" then
      return n
    end
  end
  return fallback
end

-- Modern Retail / MoP Classic / Cata API (C_TradeSkillUI)
-- ONLY called when a profession window is actually open and ready.
local function scanModernTradeSkill(rec, now)
  if not (C_TradeSkillUI and C_TradeSkillUI.GetAllRecipeIDs and C_TradeSkillUI.GetRecipeCooldown) then
    return false
  end
  if C_TradeSkillUI.IsTradeSkillReady and not C_TradeSkillUI.IsTradeSkillReady() then
    return false
  end
  if C_TradeSkillUI.IsDataSourceChanging and C_TradeSkillUI.IsDataSourceChanging() then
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
    local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
    -- Only inspect recipes the character has actually learned (prevents unlearned recipes sharing a daily reset from flooding)
    if rInfo and rInfo.learned and type(rInfo.name) == "string" and rInfo.name ~= "" then
      local rName = rInfo.name
      local normKey = "cd:" .. string.lower(rName)
      local alreadyTracked = rec.cooldowns[normKey] ~= nil
      local notable = isNotableCooldownRecipe(rName)
      local cd, isDayCooldown, charges, maxCharges = C_TradeSkillUI.GetRecipeCooldown(recipeID)

      local hasMultiCharges = type(maxCharges) == "number" and maxCharges > 1 and type(charges) == "number"
      if hasMultiCharges then
        -- Multi-charge recipes are only locked out when 0 charges remain; otherwise charges are available right now
        if charges == 0 and cd and cd > GCD_MAX_SECONDS and cd <= MAX_COOLDOWN_SECONDS
          and (cd >= MIN_COOLDOWN_SECONDS or isDayCooldown or alreadyTracked or notable)
        then
          local dur = isDayCooldown and math.max(cd, 86400) or cd
          recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, dur, true, false)
        elseif alreadyTracked or notable then
          recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, 0, 0, true, true)
        end
      else
        if cd and cd > GCD_MAX_SECONDS and cd <= MAX_COOLDOWN_SECONDS then
          if cd >= MIN_COOLDOWN_SECONDS or isDayCooldown or alreadyTracked or notable then
            local dur = isDayCooldown and math.max(cd, 86400) or cd
            recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, cd, dur, true, false)
          end
        elseif not cd or cd <= 0 then
          if alreadyTracked or notable then
            recordCooldown(rec, now, "recipe:" .. tostring(recipeID), rName, profName, 0, 0, true, true)
          end
        end
      end
    end
  end
  return true
end

-- Classic / TBC Anniversary / Era / WoW Forever API (GetNumTradeSkills / GetTradeSkillCooldown)
local function scanClassicTradeSkill(rec, now)
  if not (GetNumTradeSkills and GetTradeSkillCooldown and GetTradeSkillInfo) then
    return false
  end
  local num = GetNumTradeSkills()
  if not num or num <= 0 then
    return false
  end

  local profName = (GetTradeSkillLine and select(1, GetTradeSkillLine())) or "Trade Skill"
  if not profName or profName == "" or profName == "UNKNOWN" then
    return false
  end

  for i = 1, num do
    local skillName, skillType = GetTradeSkillInfo(i)
    if skillName and skillName ~= "" and skillType ~= "header" and skillType ~= "subheader" then
      local cd = GetTradeSkillCooldown(i)
      local key = "classic:" .. profName .. ":" .. skillName
      local normKey = "cd:" .. string.lower(skillName)
      local alreadyTracked = rec.cooldowns[normKey] ~= nil
      local notable = isNotableCooldownRecipe(skillName)

      if cd and cd > GCD_MAX_SECONDS and cd <= MAX_COOLDOWN_SECONDS then
        if cd >= MIN_COOLDOWN_SECONDS or alreadyTracked or notable then
          recordCooldown(rec, now, key, skillName, profName, cd, cd, true, false)
        end
      elseif not cd or cd <= 0 then
        if alreadyTracked or notable then
          -- Authoritatively Ready in the currently open profession window
          recordCooldown(rec, now, key, skillName, profName, 0, 0, true, true)
        end
      end
    end
  end
  return true
end

-- Direct spell / item cooldown check (works even when profession window is closed)
local function scanKnownCooldowns(rec, now)
  local uptime = GetTime and GetTime() or 0
  local toc = getClientTocVersion()

  for _, entry in ipairs(KNOWN_COOLDOWNS) do
    local label = entry.isItem and entry.name or resolveSpellLabel(entry.id, entry.name)
    local normKey = "cd:" .. string.lower(label)
    local alreadyTracked = rec.cooldowns[normKey] ~= nil

    if isEntryApplicableForClient(entry, toc) then
      local hasIt = false
      local start, duration, enabled
      local authoritativeReady = false

      if entry.isItem then
        local count = (C_Item and C_Item.GetItemCount and C_Item.GetItemCount(entry.id, true))
          or (GetItemCount and GetItemCount(entry.id, true))
          or 0
        if count > 0 then
          hasIt = true
          if C_Container and C_Container.GetItemCooldown then
            start, duration, enabled = C_Container.GetItemCooldown(entry.id)
          elseif C_Item and C_Item.GetItemCooldown then
            start, duration, enabled = C_Item.GetItemCooldown(entry.id)
          elseif GetItemCooldown then
            start, duration, enabled = GetItemCooldown(entry.id)
          end
          if start == 0 and duration == 0 and enabled ~= 0 and enabled ~= false then
            authoritativeReady = true
          end
        end
      else
        if isSpellKnownByPlayer(entry.id) or alreadyTracked then
          hasIt = true
          if C_Spell and C_Spell.GetSpellCooldown then
            local info = C_Spell.GetSpellCooldown(entry.id)
            if info then
              start = info.startTime
              duration = info.duration
              enabled = info.isEnabled
            end
          elseif GetSpellCooldown then
            start, duration, enabled = GetSpellCooldown(entry.id)
          end
        end
      end

      if hasIt then
        local remaining = computeSpellOrItemRemaining(start, duration, enabled, uptime)
        local dur = (remaining > 0 and type(duration) == "number") and duration or 0
        recordCooldown(
          rec,
          now,
          (entry.isItem and "item:" or "spell:") .. tostring(entry.id),
          label,
          entry.profession,
          remaining,
          dur,
          true,
          authoritativeReady
        )
      end
    end
  end
end

local function scanOpenTradeSkill()
  local rec, now = ensureCharacterRecord()
  if not rec then return end
  -- Scan known items/spells first, then let the open profession window's direct server cooldown API take final precedence
  scanKnownCooldowns(rec, now)
  if not scanModernTradeSkill(rec, now) then
    scanClassicTradeSkill(rec, now)
  end
  pruneIfEmpty(getCharKey())
end

local function scanKnownOnly()
  local rec, now = ensureCharacterRecord()
  if not rec then return end
  scanKnownCooldowns(rec, now)
  pruneIfEmpty(getCharKey())
end

local tradeSkillScanSeq = 0
local function scheduleTradeSkillScan()
  pcall(scanOpenTradeSkill)
  if C_Timer and C_Timer.After then
    tradeSkillScanSeq = tradeSkillScanSeq + 1
    local seq = tradeSkillScanSeq
    C_Timer.After(0.35, function()
      if seq == tradeSkillScanSeq then
        pcall(scanOpenTradeSkill)
      end
    end)
    C_Timer.After(1.2, function()
      if seq == tradeSkillScanSeq then
        pcall(scanOpenTradeSkill)
      end
    end)
  end
end

local function isTradeSkillWindowOpen()
  if ProfessionsFrame and ProfessionsFrame.IsShown and ProfessionsFrame:IsShown() then
    return true
  end
  if TradeSkillFrame and TradeSkillFrame.IsShown and TradeSkillFrame:IsShown() then
    return true
  end
  if CraftFrame and CraftFrame.IsShown and CraftFrame:IsShown() then
    return true
  end
  if SkilletFrame and SkilletFrame.IsShown and SkilletFrame:IsShown() then
    return true
  end
  if ATSWFrame and ATSWFrame.IsShown and ATSWFrame:IsShown() then
    return true
  end
  return false
end

local function scanBackgroundCooldownEvent()
  if isTradeSkillWindowOpen() then
    scanOpenTradeSkill()
  else
    scanKnownOnly()
  end
end

local cooldownUpdatePending = false
local function scheduleCooldownEventScan(delay)
  if InCombatLockdown and InCombatLockdown() then
    return
  end
  if C_Timer and C_Timer.After then
    if not cooldownUpdatePending then
      cooldownUpdatePending = true
      C_Timer.After(delay or 0.45, function()
        cooldownUpdatePending = false
        if not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanBackgroundCooldownEvent)
        end
      end)
    end
  else
    pcall(scanBackgroundCooldownEvent)
  end
end

local frame = CreateFrame("Frame")
for _, ev in ipairs({
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "TRADE_SKILL_SHOW",
  "TRADE_SKILL_UPDATE",
  "TRADE_SKILL_LIST_UPDATE",
  "CRAFT_SHOW",
  "CRAFT_UPDATE",
  "UNIT_SPELLCAST_SUCCEEDED",
  "SPELL_UPDATE_COOLDOWN",
  "BAG_UPDATE_COOLDOWN",
}) do
  pcall(function()
    frame:RegisterEvent(ev)
  end)
end

frame:SetScript("OnEvent", function(_, event, arg1, _, arg3)
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    pcall(scanKnownOnly)
    if C_Timer and C_Timer.After then
      C_Timer.After(2.0, function()
        if not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanKnownOnly)
        end
      end)
    end
  elseif event == "UNIT_SPELLCAST_SUCCEEDED" then
    if arg1 ~= "player" then
      return
    end
    if type(arg3) == "number" and KNOWN_SPELLS_BY_ID[arg3] then
      sessionCastSpells[arg3] = true
    end
    if InCombatLockdown and InCombatLockdown() then
      return
    end
    scheduleCooldownEventScan(0.4)
    if C_Timer and C_Timer.After then
      C_Timer.After(1.5, function()
        if not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanBackgroundCooldownEvent)
        end
      end)
    end
  elseif event == "SPELL_UPDATE_COOLDOWN" or event == "BAG_UPDATE_COOLDOWN" then
    scheduleCooldownEventScan(0.5)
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
    print("|cFF818CF8LiteForge Companion:|r Tracked " .. tostring(count) .. " cooldown(s) for " .. playerName .. ": " .. table.concat(names, ", "))
  else
    print("|cFF818CF8LiteForge Companion:|r Loaded for " .. playerName .. " (0 long tradeskill cooldowns found yet — open your profession window and run /lc again).")
  end
end
