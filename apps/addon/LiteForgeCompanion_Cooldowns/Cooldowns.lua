-- LiteForgeCompanion_Cooldowns: Disableable child addon for 1h+ profession cooldown tracking.
local LFC = _G.LiteForgeCompanionCore
if not LFC then return end

local MIN_COOLDOWN_SECONDS = LFC.MIN_COOLDOWN_SECONDS
local MAX_COOLDOWN_SECONDS = LFC.MAX_COOLDOWN_SECONDS
local UINT32_WRAP_SECONDS = LFC.UINT32_WRAP_SECONDS
local GCD_MAX_SECONDS = 10
local getClientTocVersion = LFC.getClientTocVersion
local sanitizeReadyAt = LFC.sanitizeReadyAt
local ensureCharacterRecord = LFC.ensureCharacterRecord

-- ============================================================================
-- 1. Tradeskill Cooldown Registry
-- ============================================================================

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
local KNOWN_ITEM_NAMES = {}
for _, entry in ipairs(KNOWN_COOLDOWNS) do
  if entry.isItem then
    KNOWN_ITEM_NAMES[string.lower(entry.name)] = true
  else
    KNOWN_SPELLS_BY_ID[entry.id] = entry
  end
end

local sessionCastSpells = {}

--- Returns true only if the currently open trade skill window belongs to the logged-in player
--- (never another player's chat link, guild profession, or NPC crafting window).
local function isOwnTradeSkillWindow()
  if C_TradeSkillUI then
    if C_TradeSkillUI.IsTradeSkillLinked then
      local ok, isLinked = pcall(C_TradeSkillUI.IsTradeSkillLinked)
      if ok and isLinked then return false end
    end
    if C_TradeSkillUI.IsTradeSkillGuild then
      local ok, isGuild = pcall(C_TradeSkillUI.IsTradeSkillGuild)
      if ok and isGuild then return false end
    end
    if C_TradeSkillUI.IsNPCCrafting then
      local ok, isNpc = pcall(C_TradeSkillUI.IsNPCCrafting)
      if ok and isNpc then return false end
    end
  end
  if IsTradeSkillLinked then
    local ok, isLinked = pcall(IsTradeSkillLinked)
    if ok and isLinked then return false end
  end
  if IsTradeSkillGuild then
    local ok, isGuild = pcall(IsTradeSkillGuild)
    if ok and isGuild then return false end
  end
  return true
end

local function playerHasProfession(learnedProfs, profsReliable, professionName)
  if not profsReliable then return true end
  local low = string.lower(tostring(professionName or ""))
  if low == "" or low == "trade skill" then return true end
  if not LFC.KNOWN_PROFESSIONS_SET or not LFC.KNOWN_PROFESSIONS_SET[low] then
    return true
  end
  return learnedProfs[low] ~= nil
end

--- Remove any tracked cooldowns belonging to professions the current character no longer has.
local function pruneDroppedProfessionCooldowns(rec, learnedProfs, profsReliable)
  if not profsReliable or type(rec.cooldowns) ~= "table" then return end
  for k, cd in pairs(rec.cooldowns) do
    if type(cd) == "table" and type(cd.profession) == "string" then
      if not playerHasProfession(learnedProfs, true, cd.profession) then
        rec.cooldowns[k] = nil
      end
    end
  end
end


local function isEntryApplicableForClient(entry, toc)
  if toc <= 0 then return true end
  if entry.minToc and toc < entry.minToc then return false end
  if entry.maxToc and toc > entry.maxToc then return false end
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

-- ============================================================================
-- 2. Tradeskill Cooldown Scanner
-- ============================================================================

local function computeSpellOrItemRemaining(start, duration, enabled, uptime)
  if enabled == 0 or enabled == false then return 0 end
  if type(start) ~= "number" or type(duration) ~= "number" or type(uptime) ~= "number" then return 0 end
  if start == 0 or duration < MIN_COOLDOWN_SECONDS or duration > MAX_COOLDOWN_SECONDS then return 0 end
  if math.abs(start - 4294967.295) < 0.05 and math.abs(uptime - start) > 5 then return 0 end
  local k = math.floor((uptime + 5 - start) / UINT32_WRAP_SECONDS)
  local adjustedStart = start + (k * UINT32_WRAP_SECONDS)
  local rem = (adjustedStart + duration) - uptime
  if rem <= 0 or rem > duration + 5 or rem > MAX_COOLDOWN_SECONDS then return 0 end
  return rem
end

local function recordCooldown(rec, now, key, name, profession, remainingSec, durationSec, allowReady, authoritativeReady)
  local rem = (type(remainingSec) == "number" and remainingSec > 0) and remainingSec or 0
  if rem > MAX_COOLDOWN_SECONDS then return end

  local label = tostring(name or key)
  local lowerLabel = string.lower(label)
  local normKey = "cd:" .. lowerLabel
  local existing = rec.cooldowns[normKey]
  local isAlreadyTracked = type(existing) == "table"

  if rem <= 0 and not allowReady and not isAlreadyTracked then return end
  if rem > 0 and rem < MIN_COOLDOWN_SECONDS and not allowReady and not isAlreadyTracked then return end

  local readyAt = math.floor(now + rem)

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
        readyAt = cleanExisting
      elseif cleanExisting > 0 and cleanExisting <= now then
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

local function isSpellKnownByPlayer(spellId)
  if sessionCastSpells[spellId] then return true end
  if C_SpellBook and C_SpellBook.IsSpellKnown and C_SpellBook.IsSpellKnown(spellId) then return true end
  if C_SpellBook and C_SpellBook.IsSpellInSpellBook and C_SpellBook.IsSpellInSpellBook(spellId) then return true end
  if IsSpellKnown and IsSpellKnown(spellId) then return true end
  if IsPlayerSpell and IsPlayerSpell(spellId) then return true end
  return false
end

local function resolveSpellLabel(spellId, fallback)
  if C_Spell and C_Spell.GetSpellName then
    local n = C_Spell.GetSpellName(spellId)
    if n and n ~= "" then return n end
  elseif GetSpellInfo then
    local n = GetSpellInfo(spellId)
    if n and n ~= "" then return n end
  end
  return fallback
end

local function scanModernTradeSkill(rec, now)
  if not isOwnTradeSkillWindow() then return false end
  if not (C_TradeSkillUI and C_TradeSkillUI.GetAllRecipeIDs and C_TradeSkillUI.GetRecipeCooldown) then return false end
  if C_TradeSkillUI.IsTradeSkillReady and not C_TradeSkillUI.IsTradeSkillReady() then return false end
  if C_TradeSkillUI.IsDataSourceChanging and C_TradeSkillUI.IsDataSourceChanging() then return false end
  local recipeIDs = C_TradeSkillUI.GetAllRecipeIDs()
  if type(recipeIDs) ~= "table" or #recipeIDs == 0 then return false end

  local profName = "Trade Skill"
  if C_TradeSkillUI.GetBaseProfessionInfo then
    local info = C_TradeSkillUI.GetBaseProfessionInfo()
    if info and info.professionName and info.professionName ~= "" then profName = info.professionName end
  elseif C_TradeSkillUI.GetTradeSkillLine then
    local _, lineName = C_TradeSkillUI.GetTradeSkillLine()
    if lineName and lineName ~= "" then profName = lineName end
  end

  local learnedProfs, profsReliable = LFC.getPlayerLearnedProfessions()
  if not playerHasProfession(learnedProfs, profsReliable, profName) then
    return false
  end

  local seenLearnedNames = {}
  local learnedCount = 0
  for _, recipeID in ipairs(recipeIDs) do
    local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
    if rInfo and rInfo.learned and type(rInfo.name) == "string" and rInfo.name ~= "" then
      local rName = rInfo.name
      local lowerName = string.lower(rName)
      seenLearnedNames[lowerName] = true
      learnedCount = learnedCount + 1
      local normKey = "cd:" .. lowerName
      local alreadyTracked = rec.cooldowns[normKey] ~= nil
      local notable = isNotableCooldownRecipe(rName)
      local cd, isDayCooldown, charges, maxCharges = C_TradeSkillUI.GetRecipeCooldown(recipeID)

      local hasMultiCharges = type(maxCharges) == "number" and maxCharges > 1 and type(charges) == "number"
      if hasMultiCharges then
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

  -- Authoritatively prune stale non-item cooldowns for this profession that are no longer learned
  if learnedCount > 0 and profName ~= "Trade Skill" then
    local lowProf = string.lower(profName)
    for k, cd in pairs(rec.cooldowns) do
      if type(cd) == "table" and string.lower(tostring(cd.profession or "")) == lowProf then
        local lowCdName = string.lower(tostring(cd.name or ""))
        if not KNOWN_ITEM_NAMES[lowCdName] and not seenLearnedNames[lowCdName] then
          rec.cooldowns[k] = nil
        end
      end
    end
  end
  return true
end

local function scanClassicTradeSkill(rec, now)
  if not isOwnTradeSkillWindow() then return false end
  if not (GetNumTradeSkills and GetTradeSkillCooldown and GetTradeSkillInfo) then return false end
  local num = GetNumTradeSkills()
  if not num or num <= 0 then return false end
  local profName = (GetTradeSkillLine and select(1, GetTradeSkillLine())) or "Trade Skill"
  if not profName or profName == "" or profName == "UNKNOWN" then return false end

  local learnedProfs, profsReliable = LFC.getPlayerLearnedProfessions()
  if not playerHasProfession(learnedProfs, profsReliable, profName) then
    return false
  end

  local seenSkillNames = {}
  local skillCount = 0
  for i = 1, num do
    local skillName, skillType = GetTradeSkillInfo(i)
    if skillName and skillName ~= "" and skillType ~= "header" and skillType ~= "subheader" then
      local lowerName = string.lower(skillName)
      seenSkillNames[lowerName] = true
      skillCount = skillCount + 1
      local cd = GetTradeSkillCooldown(i)
      local key = "classic:" .. profName .. ":" .. skillName
      local normKey = "cd:" .. lowerName
      local alreadyTracked = rec.cooldowns[normKey] ~= nil
      local notable = isNotableCooldownRecipe(skillName)

      if cd and cd > GCD_MAX_SECONDS and cd <= MAX_COOLDOWN_SECONDS then
        if cd >= MIN_COOLDOWN_SECONDS or alreadyTracked or notable then
          recordCooldown(rec, now, key, skillName, profName, cd, cd, true, false)
        end
      elseif not cd or cd <= 0 then
        if alreadyTracked or notable then
          recordCooldown(rec, now, key, skillName, profName, 0, 0, true, true)
        end
      end
    end
  end

  -- Only prune if we saw an unfiltered recipe list (no active search/subclass filter)
  local hasFilter = false
  if GetTradeSkillItemNameFilter then
    local f = GetTradeSkillItemNameFilter()
    if type(f) == "string" and f ~= "" then hasFilter = true end
  end
  if (not hasFilter) and skillCount > 0 and profName ~= "Trade Skill" then
    local lowProf = string.lower(profName)
    for k, cd in pairs(rec.cooldowns) do
      if type(cd) == "table" and string.lower(tostring(cd.profession or "")) == lowProf then
        local lowCdName = string.lower(tostring(cd.name or ""))
        if not KNOWN_ITEM_NAMES[lowCdName] and not seenSkillNames[lowCdName] then
          rec.cooldowns[k] = nil
        end
      end
    end
  end
  return true
end

local function scanKnownCooldowns(rec, now)
  local uptime = GetTime and GetTime() or 0
  local toc = getClientTocVersion()
  local learnedProfs, profsReliable = LFC.getPlayerLearnedProfessions()

  -- First prune any cooldowns from professions this character no longer knows
  pruneDroppedProfessionCooldowns(rec, learnedProfs, profsReliable)

  for _, entry in ipairs(KNOWN_COOLDOWNS) do
    local label = entry.isItem and entry.name or resolveSpellLabel(entry.id, entry.name)
    local normKey = "cd:" .. string.lower(label)
    local alreadyTracked = rec.cooldowns[normKey] ~= nil

    if isEntryApplicableForClient(entry, toc) then
      local knowsProf = playerHasProfession(learnedProfs, profsReliable, entry.profession)
      local hasIt = false
      local start, duration, enabled
      local authoritativeReady = false

      if entry.isItem then
        -- Explicitly exclude Warband / Account Bank (5th arg = false) so other alts' items never leak
        local count = (C_Item and C_Item.GetItemCount and C_Item.GetItemCount(entry.id, true, false, true, false))
          or (GetItemCount and GetItemCount(entry.id, true, false, true, false))
          or 0
        if count > 0 and knowsProf then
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
        elseif alreadyTracked then
          -- Prune item cooldown if character no longer owns the item or dropped the profession
          rec.cooldowns[normKey] = nil
        end
      else
        if knowsProf and isSpellKnownByPlayer(entry.id) then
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
        elseif alreadyTracked and not knowsProf then
          -- Character no longer has this profession: prune stale spell cooldown
          rec.cooldowns[normKey] = nil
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
  scanKnownCooldowns(rec, now)
  if not scanModernTradeSkill(rec, now) then
    scanClassicTradeSkill(rec, now)
  end
end

local function scanKnownOnly()
  local rec, now = ensureCharacterRecord()
  if not rec then return end
  scanKnownCooldowns(rec, now)
end

local tradeSkillScanSeq = 0
local function scheduleTradeSkillScan()
  if not LFC.isModuleActive("cooldowns") then return end
  pcall(scanOpenTradeSkill)
  if C_Timer and C_Timer.After then
    tradeSkillScanSeq = tradeSkillScanSeq + 1
    local seq = tradeSkillScanSeq
    C_Timer.After(0.35, function()
      if seq == tradeSkillScanSeq and LFC.isModuleActive("cooldowns") then pcall(scanOpenTradeSkill) end
    end)
    C_Timer.After(1.2, function()
      if seq == tradeSkillScanSeq and LFC.isModuleActive("cooldowns") then pcall(scanOpenTradeSkill) end
    end)
  end
end

local function isTradeSkillWindowOpen()
  if ProfessionsFrame and ProfessionsFrame.IsShown and ProfessionsFrame:IsShown() then return true end
  if TradeSkillFrame and TradeSkillFrame.IsShown and TradeSkillFrame:IsShown() then return true end
  if CraftFrame and CraftFrame.IsShown and CraftFrame:IsShown() then return true end
  if SkilletFrame and SkilletFrame.IsShown and SkilletFrame:IsShown() then return true end
  if ATSWFrame and ATSWFrame.IsShown and ATSWFrame:IsShown() then return true end
  return false
end

local function scanBackgroundCooldownEvent()
  if not LFC.isModuleActive("cooldowns") then return end
  if isTradeSkillWindowOpen() and isOwnTradeSkillWindow() then
    scanOpenTradeSkill()
  else
    scanKnownOnly()
  end
end

local cooldownUpdatePending = false
local function scheduleCooldownEventScan(delay)
  if not LFC.isModuleActive("cooldowns") then return end
  if InCombatLockdown and InCombatLockdown() then return end
  if C_Timer and C_Timer.After then
    if not cooldownUpdatePending then
      cooldownUpdatePending = true
      C_Timer.After(delay or 0.45, function()
        cooldownUpdatePending = false
        if LFC.isModuleActive("cooldowns") and not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanBackgroundCooldownEvent)
        end
      end)
    end
  else
    pcall(scanBackgroundCooldownEvent)
  end
end

LFC.registerModule("cooldowns", {
  scan = scanOpenTradeSkill,
  scanKnown = scanKnownOnly,
  onEnable = function() pcall(scanKnownOnly) end,
})

local cdFrame = CreateFrame("Frame")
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
  "SKILL_LINES_CHANGED",
}) do
  pcall(function() cdFrame:RegisterEvent(ev) end)
end

cdFrame:SetScript("OnEvent", function(_, event, arg1, _, arg3)
  if not LFC.isModuleActive("cooldowns") then return end
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    pcall(scanKnownOnly)
    if C_Timer and C_Timer.After then
      C_Timer.After(2.0, function()
        if LFC.isModuleActive("cooldowns") and not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanKnownOnly)
        end
      end)
    end
  elseif event == "UNIT_SPELLCAST_SUCCEEDED" then
    if LFC.isSafeString and not LFC.isSafeString(arg1) then return end
    if arg1 ~= "player" then return end
    if (not LFC.isSafeNumber or LFC.isSafeNumber(arg3)) and type(arg3) == "number" and KNOWN_SPELLS_BY_ID[arg3] then
      sessionCastSpells[arg3] = true
    end
    if InCombatLockdown and InCombatLockdown() then return end
    scheduleCooldownEventScan(0.4)
    if C_Timer and C_Timer.After then
      C_Timer.After(1.5, function()
        if LFC.isModuleActive("cooldowns") and not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanBackgroundCooldownEvent)
        end
      end)
    end
  elseif event == "SPELL_UPDATE_COOLDOWN" or event == "BAG_UPDATE_COOLDOWN" or event == "SKILL_LINES_CHANGED" then
    scheduleCooldownEventScan(0.5)
  else
    scheduleTradeSkillScan()
  end
end)
