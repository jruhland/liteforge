-- LiteForge Companion: Cross-flavor tradeskill cooldown exporter + synced WoW Forever Leveling Guide HUD.
-- Works on WoW Forever, Classic (Era / TBC Anniversary / Cata / MoP), and Retail (TWW / Midnight).
-- Exports 1h+ tradeskill cooldowns AND syncs character quest/route progress bidirectionally with LiteForge.

local ADDON_NAME = ...
local MIN_COOLDOWN_SECONDS = 3600 -- Track long cooldowns (>= 1 hour)
local MAX_COOLDOWN_SECONDS = 14 * 86400 -- 14 days max valid tradeskill cooldown
local UINT32_WRAP_SECONDS = 4294967.296 -- 2^32 ms in seconds (GetTime() uint32 underflow wrap)
local UINT32_WRAP_INT = 4294967
local GCD_MAX_SECONDS = 10 -- Ignore GCD / short cast recovery timers
local HISTORY_LIMIT = 60

local atan2 = math.atan2 or function(y, x)
  if x > 0 then return math.atan(y / x) end
  if x < 0 and y >= 0 then return math.atan(y / x) + math.pi end
  if x < 0 and y < 0 then return math.atan(y / x) - math.pi end
  if x == 0 and y > 0 then return math.pi / 2 end
  if x == 0 and y < 0 then return -math.pi / 2 end
  return 0
end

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
for _, entry in ipairs(KNOWN_COOLDOWNS) do
  if not entry.isItem then
    KNOWN_SPELLS_BY_ID[entry.id] = entry
  end
end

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

local function isForeverClient()
  local toc = getClientTocVersion()
  if toc >= 16000 and toc < 20000 then
    return true
  end
  local realm = (GetRealmName and GetRealmName()) or ""
  if string.find(string.lower(realm), "forever") ~= nil then
    return true
  end
  return false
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

local function normalizeRaceKey(raceFile, raceName)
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
      for _, cd in pairs(charRec.cooldowns) do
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

local function updateCharacterTelemetry(rec)
  local _, classFile = UnitClass("player")
  local raceName, raceFile
  if UnitRace then
    raceName, raceFile = UnitRace("player")
  end
  local raceKey = normalizeRaceKey(raceFile, raceName)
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

local desktopSyncMergedForSession = {}

local function mergeDesktopSyncIfNewer(charKey, name, rec)
  if desktopSyncMergedForSession[charKey] then
    return
  end
  desktopSyncMergedForSession[charKey] = true

  if type(LiteForgeDesktopSync) ~= "table" or type(LiteForgeDesktopSync.characters) ~= "table" then
    return
  end
  local desk = LiteForgeDesktopSync.characters[charKey]
  if not desk and name then
    local lowerName = string.lower(name)
    for k, candidate in pairs(LiteForgeDesktopSync.characters) do
      if string.lower(k) == lowerName or (type(candidate) == "table" and type(candidate.name) == "string" and string.lower(candidate.name) == lowerName) then
        desk = candidate
        break
      end
    end
  end
  if type(desk) ~= "table" then
    return
  end

  if type(rec.guide) ~= "table" then
    rec.guide = { progress = {}, stepNotes = {}, history = {}, hud = {} }
  end
  local deskTs = tonumber(desk.updatedAt) or 0
  local localTs = tonumber(rec.guide.updatedAt) or 0
  local lastDeskTs = tonumber(rec.guide.lastDesktopSyncAt) or 0

  if deskTs > 0 and deskTs > localTs and deskTs ~= lastDeskTs then
    if type(desk.settings) == "table" then
      local dCls = tostring(desk.settings.class or "")
      rec.guide.settings = {
        race = tostring(desk.settings.race or ""),
        class = dCls,
        start = tostring(desk.settings.start or ""),
        spec = (dCls ~= "") and normalizeSpecForClass(dCls, desk.settings.spec) or tostring(desk.settings.spec or ""),
      }
    end
    if type(desk.progress) == "table" then
      local cleanProg = {}
      for sid, st in pairs(desk.progress) do
        if st == "done" or st == "skipped" or st == "deferred" then
          cleanProg[sid] = st
        end
      end
      rec.guide.progress = cleanProg
    end
    if type(desk.stepNotes) == "table" then
      local cleanNotes = {}
      for sid, nt in pairs(desk.stepNotes) do
        if type(nt) == "string" and nt ~= "" then
          cleanNotes[sid] = nt
        end
      end
      rec.guide.stepNotes = cleanNotes
    end
    rec.guide.updatedAt = deskTs
    rec.guide.lastDesktopSyncAt = deskTs
  end
end

local function ensureCharacterRecord()
  local key, name, realm = getCharKey()
  if not key then
    return nil, nil, nil
  end
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = {}
  end
  if type(LiteForgeCompanionDB.characters) ~= "table" then
    LiteForgeCompanionDB.characters = {}
  end
  LiteForgeCompanionDB.schemaVersion = 3

  local now = time()
  sanitizeAllSavedCooldowns(now)

  local rec = LiteForgeCompanionDB.characters[key]
  if type(rec) ~= "table" then
    rec = { cooldowns = {} }
    LiteForgeCompanionDB.characters[key] = rec
  end
  rec.name = name
  rec.realm = realm
  rec.lastSeen = now
  if type(rec.cooldowns) ~= "table" then
    rec.cooldowns = {}
  end
  if type(rec.quests) ~= "table" then
    rec.quests = { completedCsv = "", active = {} }
  end
  if type(rec.guide) ~= "table" then
    rec.guide = { progress = {}, stepNotes = {}, history = {}, hud = {} }
  end
  if type(rec.guide.progress) ~= "table" then rec.guide.progress = {} end
  if type(rec.guide.stepNotes) ~= "table" then rec.guide.stepNotes = {} end
  if type(rec.guide.history) ~= "table" then rec.guide.history = {} end
  if type(rec.guide.hud) ~= "table" then rec.guide.hud = {} end
  if rec.guide.hud.autoSync == nil then rec.guide.hud.autoSync = true end

  updateCharacterTelemetry(rec)
  mergeDesktopSyncIfNewer(key, name, rec)

  return rec, now, key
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

  for _, recipeID in ipairs(recipeIDs) do
    local rInfo = C_TradeSkillUI.GetRecipeInfo and C_TradeSkillUI.GetRecipeInfo(recipeID)
    if rInfo and rInfo.learned and type(rInfo.name) == "string" and rInfo.name ~= "" then
      local rName = rInfo.name
      local normKey = "cd:" .. string.lower(rName)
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
  return true
end

local function scanClassicTradeSkill(rec, now)
  if not (GetNumTradeSkills and GetTradeSkillCooldown and GetTradeSkillInfo) then return false end
  local num = GetNumTradeSkills()
  if not num or num <= 0 then return false end
  local profName = (GetTradeSkillLine and select(1, GetTradeSkillLine())) or "Trade Skill"
  if not profName or profName == "" or profName == "UNKNOWN" then return false end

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
          recordCooldown(rec, now, key, skillName, profName, 0, 0, true, true)
        end
      end
    end
  end
  return true
end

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

-- ============================================================================
-- 3. Leveling Guide Engine & Live Quest Sync
-- ============================================================================

local RACE_CLASSES = {
  tauren   = { druid = true, hunter = true, shaman = true, warrior = true },
  orc      = { hunter = true, mage = true, rogue = true, shaman = true, warlock = true, warrior = true },
  troll    = { hunter = true, mage = true, priest = true, rogue = true, shaman = true, warlock = true, warrior = true },
  undead   = { mage = true, paladin = true, priest = true, rogue = true, warlock = true, warrior = true },
  skyborne = { druid = true, hunter = true, mage = true, rogue = true, shaman = true, warrior = true },
  human    = { hunter = true, mage = true, paladin = true, priest = true, rogue = true, warlock = true, warrior = true },
  dwarf    = { hunter = true, mage = true, paladin = true, priest = true, rogue = true, shaman = true, warlock = true, warrior = true },
  nightelf = { druid = true, hunter = true, mage = true, priest = true, rogue = true, warrior = true },
  gnome    = { hunter = true, mage = true, priest = true, rogue = true, warlock = true, warrior = true },
}

local ALLIANCE_RACES = {
  human = "elwynn",
  dwarf = "dunmorogh",
  nightelf = "teldrassil",
  gnome = "dunmorogh",
}

local DEFAULT_CLASS_SPECS = {
  druid   = "feral",
  hunter  = "bm",
  mage    = "frost",
  paladin = "ret",
  priest  = "shadow",
  rogue   = "combat",
  shaman  = "enhancement",
  warlock = "affliction",
  warrior = "arms",
}

local function normalizeSpecForClass(cls, spec)
  local c = string.lower(tostring(cls or ""))
  local s = string.lower(tostring(spec or ""))
  if c == "warrior" then
    return (s == "prot") and "prot" or "arms"
  elseif c == "paladin" then
    return (s == "prot") and "prot" or "ret"
  end
  return DEFAULT_CLASS_SPECS[c] or ""
end

local function getClassGuide(cls)
  if type(LiteForgeGuideData) ~= "table" or type(LiteForgeGuideData.classGuides) ~= "table" then
    return nil
  end
  return LiteForgeGuideData.classGuides[string.lower(tostring(cls or ""))]
end

local function getSpecPlan(cls, spec)
  local cg = getClassGuide(cls)
  if type(cg) ~= "table" or type(cg.specs) ~= "table" then return nil end
  local eff = normalizeSpecForClass(cls, spec)
  for i = 1, #cg.specs do
    if cg.specs[i].id == eff then
      return cg.specs[i]
    end
  end
  return cg.specs[1]
end

local function getSpecTalentForLevel(cls, spec, lvl)
  local sp = getSpecPlan(cls, spec)
  local l = tonumber(lvl) or 0
  if not sp or type(sp.talents) ~= "table" or l < 10 then return nil end
  local clamped = math.min(60, l)
  for i = 1, #sp.talents do
    local tb = sp.talents[i]
    if clamped >= (tb.s or 10) and clamped <= (tb.e or 60) then
      return tb
    end
  end
  return nil
end

local function getSpecTrainingForLevel(cls, spec, lvl)
  local sp = getSpecPlan(cls, spec)
  local l = tonumber(lvl) or 0
  if not sp or type(sp.training) ~= "table" or l < 2 then return nil end
  return sp.training[l]
end

local CATEGORY_STYLES = {
  ["accept"]     = { label = "ACCEPT",     r = 0.86, g = 0.68, b = 0.28, hex = "FFDCA847" },
  ["objectives"] = { label = "OBJECTIVES", r = 0.94, g = 0.45, b = 0.32, hex = "FFF07352" },
  ["turn-in"]    = { label = "TURN IN",    r = 0.26, g = 0.78, b = 0.48, hex = "FF42C77A" },
  ["travel"]     = { label = "TRAVEL",     r = 0.36, g = 0.68, b = 0.96, hex = "FF5CAEF5" },
  ["train"]      = { label = "TRAIN",      r = 0.66, g = 0.52, b = 0.96, hex = "FFA885F5" },
  ["supplies"]   = { label = "SUPPLIES",   r = 0.28, g = 0.76, b = 0.74, hex = "FF47C2BD" },
  ["note"]       = { label = "NOTE",       r = 0.58, g = 0.64, b = 0.74, hex = "FF94A3BC" },
}

local function hasGuideDataset()
  return type(LiteForgeGuideData) == "table"
    and type(LiteForgeGuideData.steps) == "table"
    and #LiteForgeGuideData.steps > 0
end

local function listContains(list, val)
  if type(list) ~= "table" then return false end
  for i = 1, #list do
    if list[i] == val then return true end
  end
  return false
end

local function isRouteReady(settings)
  if type(settings) ~= "table" then return false end
  local r, c, s = settings.race, settings.class, settings.start
  if not r or not RACE_CLASSES[r] or not RACE_CLASSES[r][c] then return false end
  if ALLIANCE_RACES[r] then
    return type(s) == "string" and s ~= ""
  end
  return s == "tauren" or s == "durotar"
end

local function matchesAudience(aud, settings)
  if type(aud) ~= "table" then return true end
  if type(settings) ~= "table" then return false end
  if type(aud.anyOf) == "table" then
    for i = 1, #aud.anyOf do
      if matchesAudience(aud.anyOf[i], settings) then return true end
    end
    return false
  end
  local leg = (settings.start == "tauren") and "mulgore" or ((type(settings.start) == "string" and settings.start ~= "") and settings.start or "durotar")
  local effSpec = normalizeSpecForClass(settings.class, settings.spec)
  if aud.starts and not listContains(aud.starts, settings.start) then return false end
  if aud.legs and not listContains(aud.legs, leg) then return false end
  if aud.races and not listContains(aud.races, settings.race) then return false end
  if aud.classes and not listContains(aud.classes, settings.class) then return false end
  if aud.specs and not listContains(aud.specs, effSpec) then return false end
  if aud.exClasses and listContains(aud.exClasses, settings.class) then return false end
  return true
end

local cachedRouteKey = nil
local cachedRouteSteps = {}
local cachedStepById = nil
local cachedPathTitleById = nil

local function ensureStepLookups()
  if cachedStepById or not hasGuideDataset() then return end
  cachedStepById = {}
  for i = 1, #LiteForgeGuideData.steps do
    local st = LiteForgeGuideData.steps[i]
    cachedStepById[st.id] = st
  end
  cachedPathTitleById = {}
  if type(LiteForgeGuideData.paths) == "table" then
    for i = 1, #LiteForgeGuideData.paths do
      local p = LiteForgeGuideData.paths[i]
      cachedPathTitleById[p.id] = p.title
    end
  end
end

local function getApplicableSteps(settings)
  if not hasGuideDataset() or not isRouteReady(settings) then
    return {}
  end
  ensureStepLookups()
  local effSpec = normalizeSpecForClass(settings.class, settings.spec)
  local key = tostring(settings.race) .. ":" .. tostring(settings.class) .. ":" .. tostring(settings.start) .. ":" .. tostring(effSpec)
  if cachedRouteKey == key then
    return cachedRouteSteps
  end

  local all = LiteForgeGuideData.steps
  local selected = {}
  for i = 1, #all do
    local step = all[i]
    if matchesAudience(step.aud, settings) then
      selected[#selected + 1] = step
    end
  end

  -- orderAfter placements
  local placements = {}
  local placementOrder = {}
  for i = 1, #selected do
    local step = selected[i]
    if type(step.after) == "table" then
      for j = 1, #step.after do
        local rule = step.after[j]
        if matchesAudience(rule.aud, settings) then
          placements[step.id] = rule.id
          placementOrder[#placementOrder + 1] = step.id
          break
        end
      end
    end
  end

  local placed = {}
  local visiting = {}
  local function placeStep(id)
    if placed[id] or not placements[id] or visiting[id] then return end
    visiting[id] = true
    local anchor = placements[id]
    placeStep(anchor)
    local stepPos, anchorPos
    for i = 1, #selected do
      if selected[i].id == id then stepPos = i end
      if selected[i].id == anchor then anchorPos = i end
    end
    if stepPos and anchorPos then
      local st = table.remove(selected, stepPos)
      for i = 1, #selected do
        if selected[i].id == anchor then
          table.insert(selected, i + 1, st)
          break
        end
      end
    end
    visiting[id] = nil
    placed[id] = true
  end

  for i = 1, #placementOrder do
    placeStep(placementOrder[i])
  end

  -- orderBefore placements
  local beforeList = {}
  for i = 1, #selected do
    if selected[i].before then
      beforeList[#beforeList + 1] = { id = selected[i].id, anchor = selected[i].before }
    end
  end
  for i = 1, #beforeList do
    local item = beforeList[i]
    if item.id ~= item.anchor then
      local stepPos, anchorExists
      for j = 1, #selected do
        if selected[j].id == item.id then stepPos = j end
        if selected[j].id == item.anchor then anchorExists = true end
      end
      if stepPos and anchorExists then
        local st = table.remove(selected, stepPos)
        for j = 1, #selected do
          if selected[j].id == item.anchor then
            table.insert(selected, j, st)
            break
          end
        end
      end
    end
  end

  cachedRouteKey = key
  cachedRouteSteps = selected
  return selected
end

local function getStepStatus(progress, step)
  if type(progress) ~= "table" or type(step) ~= "table" then return nil end
  local direct = progress[step.id]
  if direct == "done" or direct == "skipped" or direct == "deferred" then
    return direct
  end
  if step.track and step.before then
    local bst = progress[step.before]
    if bst == "done" or bst == "skipped" then
      return bst
    end
  end
  if type(step.from) == "table" and #step.from > 0 then
    local hasDeferred = false
    local allDone = true
    for i = 1, #step.from do
      local st = progress[step.from[i]]
      if not st then return nil end
      if st == "deferred" then hasDeferred = true end
      if st ~= "done" then allDone = false end
    end
    if hasDeferred then return "deferred" end
    return allDone and "done" or "skipped"
  end
  return nil
end

local function resolveStepText(step, settings)
  if type(step.vars) == "table" and isRouteReady(settings) then
    for i = 1, #step.vars do
      local v = step.vars[i]
      if matchesAudience(v.aud, settings) and v.txt then
        return v.txt
      end
    end
  end
  return step.txt or ""
end

local function getStepRequiredQuests(step, settings)
  local ids = {}
  local seen = {}
  local progOnly = {}
  if step.cat == "objectives" and type(step.objs) == "table" then
    local nonProg = {}
    for i = 1, #step.objs do
      local o = step.objs[i]
      if o.qid and matchesAudience(o.aud, settings) then
        if o.act == "progress" then
          progOnly[o.qid] = true
        else
          nonProg[o.qid] = true
        end
      end
    end
    for qid in pairs(nonProg) do
      progOnly[qid] = nil
    end
  end
  local function add(q)
    if type(q) == "number" and q > 0 and not progOnly[q] and not seen[q] then
      seen[q] = true
      ids[#ids + 1] = q
    end
  end
  if type(step.qids) == "table" then
    for i = 1, #step.qids do add(step.qids[i]) end
  end
  if type(step.objs) == "table" then
    for i = 1, #step.objs do
      local o = step.objs[i]
      if o.act ~= "progress" and matchesAudience(o.aud, settings) and o.qid then
        add(o.qid)
      end
    end
  end
  return ids
end

-- Live WoW Quest Log & World Progression queries (cross-API safe)
local liveCompletedQuests = {}
local liveActiveQuests = {}
local liveActiveQuestsByTitle = {}
local sessionTurnedInQuests = {}
local sessionTurnedInTitles = {}
local sessionAcceptedQuests = {}
local trainerSessionOpened = false
local merchantSessionOpened = false
local viewedCharKey = nil -- nil = currently logged-in character

local CLASS_COLORS_HEX = {
  WARRIOR = "FFC69B6D",
  PALADIN = "FFF48CBA",
  HUNTER  = "FFAAD372",
  ROGUE   = "FFFFF468",
  PRIEST  = "FFFFFFFF",
  SHAMAN  = "FF0070DD",
  MAGE    = "FF3FC7EB",
  WARLOCK = "FF8788EE",
  DRUID   = "FFFF7C0A",
}

local function classHexFor(cls)
  local up = string.upper(tostring(cls or ""))
  return CLASS_COLORS_HEX[up] or "FFD4A853"
end

local function titleCaseWord(s)
  if type(s) ~= "string" or s == "" then return "" end
  return string.upper(string.sub(s, 1, 1)) .. string.lower(string.sub(s, 2))
end

local function normalizeQuestTitle(raw)
  if type(raw) ~= "string" or raw == "" then return "" end
  local s = string.gsub(raw, "’", "'")
  s = string.gsub(s, "‘", "'")
  local dashPos = string.find(s, " — ", 1, true)
  if dashPos then s = string.sub(s, 1, dashPos - 1) end
  s = string.lower(s)
  s = string.gsub(s, "%.+$", "")
  s = string.gsub(s, "%s+", " ")
  s = string.match(s, "^%s*(.-)%s*$") or ""
  return s
end

local function stripQuestPartSuffix(norm)
  return (string.gsub(norm, "%s*%(%d+/%d+%)$", ""))
end

local function extractStepQuestTitle(step)
  if type(step) ~= "table" or type(step.txt) ~= "string" then return nil end
  local norm = string.gsub(string.gsub(step.txt, "’", "'"), "‘", "'")
  local lower = string.lower(norm)
  if step.cat == "accept" then
    local _, e = string.find(lower, "accept ", 1, true)
    if not e then return nil end
    local after = string.sub(norm, e + 1)
    local afterLower = string.lower(after)
    local cut = #after + 1
    for _, d in ipairs({ " from ", " by ", " at ", " on the ", " in ", " (" }) do
      local p = string.find(afterLower, d, 1, true)
      if p and p < cut then cut = p end
    end
    if cut > #after then
      local dot = string.find(after, ".", 1, true)
      if dot then cut = dot end
    end
    local t = normalizeQuestTitle(string.sub(after, 1, cut - 1))
    return (t ~= "") and t or nil
  elseif step.cat == "turn-in" then
    local _, e = string.find(lower, "turn in ", 1, true)
    if not e then return nil end
    local after = string.sub(norm, e + 1)
    local afterLower = string.lower(after)
    local cut = #after + 1
    for _, d in ipairs({ " to ", " at ", " in ", " for ", " (" }) do
      local p = string.find(afterLower, d, 1, true)
      if p and p < cut then cut = p end
    end
    if cut > #after then
      local dot = string.find(after, ".", 1, true)
      if dot then cut = dot end
    end
    local t = normalizeQuestTitle(string.sub(after, 1, cut - 1))
    return (t ~= "") and t or nil
  end
  return nil
end

local function isQuestCompletedOnServer(qid)
  if sessionTurnedInQuests[qid] then return true end
  if C_QuestLog and C_QuestLog.IsQuestFlaggedCompleted then
    local ok, res = pcall(C_QuestLog.IsQuestFlaggedCompleted, qid)
    if ok and res == true then return true end
  end
  if IsQuestFlaggedCompleted then
    local ok, res = pcall(IsQuestFlaggedCompleted, qid)
    if ok and res == true then return true end
  end
  return false
end

local function isQuestInPlayerLog(qid)
  if sessionAcceptedQuests[qid] and not sessionTurnedInQuests[qid] then return true end
  if C_QuestLog and C_QuestLog.IsOnQuest then
    local ok, res = pcall(C_QuestLog.IsOnQuest, qid)
    if ok and res == true then return true end
  end
  if C_QuestLog and C_QuestLog.GetLogIndexForQuestID then
    local ok, idx = pcall(C_QuestLog.GetLogIndexForQuestID, qid)
    if ok and type(idx) == "number" and idx > 0 then return true end
  end
  if GetQuestLogIndexByID then
    local ok, idx = pcall(GetQuestLogIndexByID, qid)
    if ok and type(idx) == "number" and idx > 0 then return true end
  end
  return false
end

local function isObjectiveLineFulfilled(text)
  if type(text) ~= "string" then return false end
  for got, req in string.gmatch(text, "(%d+)%s*/%s*(%d+)") do
    local g, r = tonumber(got), tonumber(req)
    if g and r and r > 0 then
      return g >= r
    end
  end
  return false
end

local function queryActiveQuestObjectives(qid, knownLogIdx, knownIsComp)
  local complete = (knownIsComp == 1 or knownIsComp == true)
  local lines = {}

  if C_QuestLog and C_QuestLog.IsComplete then
    local ok, res = pcall(C_QuestLog.IsComplete, qid)
    if ok and res == true then complete = true end
  elseif IsQuestComplete then
    local ok, res = pcall(IsQuestComplete, qid)
    if ok and res == true then complete = true end
  end

  if C_QuestLog and C_QuestLog.GetQuestObjectives then
    local ok, objs = pcall(C_QuestLog.GetQuestObjectives, qid)
    if ok and type(objs) == "table" and #objs > 0 then
      local allFinished = true
      for i = 1, #objs do
        local o = objs[i]
        if type(o) == "table" then
          local done = (o.finished == true) or isObjectiveLineFulfilled(o.text)
          if not done then allFinished = false end
          if type(o.text) == "string" and o.text ~= "" then
            lines[#lines + 1] = { text = o.text, done = done }
          end
        end
      end
      if allFinished then complete = true end
    end
  end

  if #lines == 0 and GetNumQuestLeaderBoards and GetQuestLogLeaderBoard then
    local logIdx = knownLogIdx
    if not logIdx and GetQuestLogIndexByID then
      local okIdx, idx = pcall(GetQuestLogIndexByID, qid)
      if okIdx and type(idx) == "number" and idx > 0 then logIdx = idx end
    end
    if type(logIdx) == "number" and logIdx > 0 then
      if GetQuestLogTitle and knownIsComp == nil then
        local _, _, _, _, _, isComp = GetQuestLogTitle(logIdx)
        if isComp and isComp == 1 then complete = true end
      end
      local numLb = GetNumQuestLeaderBoards(logIdx) or 0
      if numLb > 0 then
        local allDone = true
        for j = 1, numLb do
          local text, _, finished = GetQuestLogLeaderBoard(j, logIdx)
          local done = (finished == true or finished == 1) or isObjectiveLineFulfilled(text)
          if not done then allDone = false end
          if type(text) == "string" and text ~= "" then
            lines[#lines + 1] = { text = text, done = done }
          end
        end
        if allDone then complete = true end
      end
    end
  end

  local summaryParts = {}
  for i = 1, #lines do
    summaryParts[#summaryParts + 1] = lines[i].text
  end
  return {
    complete = complete,
    lines = lines,
    text = table.concat(summaryParts, "; "),
  }
end

local PARTIAL_STOP_WORDS = {
  kill = true, loot = true, collect = true, gather = true, find = true, from = true,
  near = true, around = true, inside = true, outside = true, north = true, south = true,
  east = true, west = true, northern = true, southern = true, eastern = true, western = true,
  during = true, first = true, loop = true, with = true, ["then"] = true, into = true,
  their = true, your = true,
}

local function isPartialObjectiveSatisfied(obj, activeInfo)
  if type(activeInfo) ~= "table" then return false end
  if activeInfo.complete then return true end
  if type(activeInfo.lines) ~= "table" or #activeInfo.lines == 0 then return false end
  if type(obj.reqs) ~= "table" or #obj.reqs == 0 then return false end

  local matchedGroups = 0
  for i = 1, #obj.reqs do
    local lowerReq = string.lower(string.gsub(string.gsub(tostring(obj.reqs[i] or ""), "’", ""), "'", ""))
    local pos = 1
    while pos <= #lowerReq do
      local sPos, ePos = string.find(lowerReq, " and ", pos, true)
      local sub = sPos and string.sub(lowerReq, pos, sPos - 1) or string.sub(lowerReq, pos)
      pos = ePos and (ePos + 1) or (#lowerReq + 1)

      local kws = {}
      local seenKw = {}
      for word in string.gmatch(sub, "[a-z]+") do
        local stem = string.gsub(string.gsub(word, "es$", ""), "s$", "")
        if #stem >= 4 and not PARTIAL_STOP_WORDS[word] and not PARTIAL_STOP_WORDS[stem] and not seenKw[stem] then
          seenKw[stem] = true
          kws[#kws + 1] = stem
        end
      end

      if #kws > 0 then
        local anyHit = false
        local anyDone = false
        for j = 1, #activeInfo.lines do
          local ln = activeInfo.lines[j]
          local lowerText = string.lower(tostring(ln.text or ""))
          local hit = false
          for k = 1, #kws do
            if string.find(lowerText, kws[k], 1, true) ~= nil then
              hit = true
              break
            end
          end
          if hit then
            anyHit = true
            if ln.done or isObjectiveLineFulfilled(ln.text) then
              anyDone = true
            end
          end
        end
        if anyHit then
          matchedGroups = matchedGroups + 1
          if not anyDone then
            return false
          end
        end
      end
    end
  end
  return matchedGroups > 0
end

local function uniqueRaceForClass(cls)
  if cls == "paladin" then return "undead" end
  return nil
end

local function inferRouteSettingsIfNeeded(rec)
  if not hasGuideDataset() then return end
  local cur = rec.guide.settings
  if isRouteReady(cur) then
    local normSpec = normalizeSpecForClass(cur.class, cur.spec)
    if cur.spec ~= normSpec then
      cur.spec = normSpec
    end
    return
  end

  local rawCls = (type(cur) == "table" and cur.class ~= "" and cur.class) or string.lower(tostring(rec.class or ""))
  local race = (type(cur) == "table" and RACE_CLASSES[cur.race] and cur.race)
    or rec.raceKey
    or uniqueRaceForClass(rawCls)
  if not race or not RACE_CLASSES[race] then return end

  local cls = (RACE_CLASSES[race][rawCls] and rawCls) or nil
  if not cls then return end

  local start = (type(cur) == "table" and type(cur.start) == "string" and cur.start ~= "" and (ALLIANCE_RACES[race] or cur.start == "tauren" or cur.start == "durotar") and cur.start) or nil
  if not start then
    if ALLIANCE_RACES[race] then
      start = ALLIANCE_RACES[race]
    else
      local mulgoreScore, durotarScore = 0, 0
    local steps = LiteForgeGuideData.steps
    for i = 1, #steps do
      local st = steps[i]
      if type(st.aud) == "table" and type(st.qids) == "table" and #st.qids > 0 then
        local q = st.qids[1]
        if liveCompletedQuests[q] or liveActiveQuests[q] then
          if st.aud.legs and listContains(st.aud.legs, "mulgore") then
            mulgoreScore = mulgoreScore + 1
          elseif st.aud.legs and listContains(st.aud.legs, "durotar") then
            durotarScore = durotarScore + 1
          end
        end
      end
    end
    if mulgoreScore > durotarScore then
      start = "tauren"
    elseif durotarScore > mulgoreScore then
      start = "durotar"
    elseif race == "tauren" or race == "skyborne" then
      start = "tauren"
    else
      start = "durotar"
    end
    end
  end

  rec.guide.settings = {
    race = race,
    class = cls,
    start = start,
    spec = normalizeSpecForClass(cls, type(cur) == "table" and cur.spec or nil),
  }
  rec.guide.updatedAt = time()
end

local function parseReachLevelRequirement(step)
  if type(step.txt) ~= "string" then return nil end
  local lvl = string.match(string.lower(step.txt), "reach level (%d+)")
  local n = lvl and tonumber(lvl)
  if n and n > 1 and n <= 60 then return n end
  return nil
end

local function parseTrainLevelRequirement(step)
  if type(step) ~= "table" then return nil end
  if type(step.txt) == "string" then
    local lvl = string.match(string.lower(step.txt), "train level (%d+)")
    local n = lvl and tonumber(lvl)
    if n and n >= 1 and n <= 60 then return n end
  end
  if step.cat == "train" and type(step.sec) == "string" then
    local slvl = string.match(string.lower(step.sec), "level (%d+)")
    local sn = slvl and tonumber(slvl)
    if sn and sn >= 1 and sn <= 60 then return sn end
  end
  return nil
end

local function parseHearthstoneBindTarget(step)
  if type(step.txt) ~= "string" then return nil end
  local target = string.match(string.lower(step.txt), "set your hearthstone to ([^%.,;]+)")
  if target then
    target = string.match(target, "^%s*(.-)%s*$")
    if target and target ~= "" then return target end
  end
  return nil
end

local function parseTravelDestination(step)
  if type(step.txt) ~= "string" then return nil end
  local lower = string.lower(string.gsub(string.gsub(step.txt, "’", "'"), "‘", "'"))
  -- Match phrases like "Travel to Sen'jin Village.", "Hearth back to Camp Narache.",
  -- "Use your hearthstone to return to the Valley of Trials.", "continue directly to Razor Hill."
  local dest = string.match(lower, "return to ([^%.,;%(]+)")
    or string.match(lower, "back to ([^%.,;%(]+)")
    or string.match(lower, "directly to ([^%.,;%(]+)")
    or string.match(lower, "pass to ([^%.,;%(]+)")
    or string.match(lower, "zeppelin to ([^%.,;%(]+)")
    or string.match(lower, "travel into ([^%.,;%(]+)")
    or string.match(lower, "travel to ([^%.,;%(]+)")
  if not dest then return nil end
  dest = string.gsub(dest, "^the%s+", "")
  dest = string.gsub(dest, "%s+and%s+.*$", "")
  dest = string.match(dest, "^%s*(.-)%s*$")
  if not dest or #dest < 3 then return nil end
  return dest
end

local pushGuideUndo -- forward declaration

local function countLevelCatchUpCandidates(rec, targetLevel)
  if type(rec) ~= "table" or not hasGuideDataset() then return 0, nil end
  local settings = rec.guide and rec.guide.settings
  if not isRouteReady(settings) then return 0, nil end
  local playerLevel = tonumber(targetLevel) or tonumber(rec.level) or 1
  if playerLevel < 3 then return 0, nil end

  local route = getApplicableSteps(settings)
  if #route == 0 then return 0, nil end
  local progress = rec.guide.progress

  local firstPendingIdx = nil
  for i = 1, #route do
    if not getStepStatus(progress, route[i]) then
      firstPendingIdx = i
      break
    end
  end
  if not firstPendingIdx then return 0, nil end

  local firstLvl = tonumber(route[firstPendingIdx].lvl) or 1
  if playerLevel < firstLvl + 2 then
    return 0, firstLvl
  end

  local cutoff = math.max(1, playerLevel - 1)
  local anchorIdx = #route + 1
  for i = 1, #route do
    local st = route[i]
    if not st.path and (tonumber(st.lvl) or 1) >= cutoff then
      anchorIdx = i
      break
    end
  end
  if anchorIdx <= firstPendingIdx then return 0, firstLvl end

  local effSpec = normalizeSpecForClass(settings.class, settings.spec)
  local latestEssentialTrainIdx = nil
  for i = 1, anchorIdx - 1 do
    local st = route[i]
    if st.cat == "train" and not getStepStatus(progress, st) then
      local tl = parseTrainLevelRequirement(st)
      if tl and tl <= playerLevel then
        local trInfo = getSpecTrainingForLevel(settings.class, effSpec, tl)
        if trInfo and trInfo.p == "essential" then
          latestEssentialTrainIdx = i
        end
      end
    end
  end

  local skippable = 0
  for i = 1, anchorIdx - 1 do
    local st = route[i]
    if not getStepStatus(progress, st) and i ~= latestEssentialTrainIdx then
      local reqs = getStepRequiredQuests(st, settings)
      local inLog = false
      for j = 1, #reqs do
        if liveActiveQuests[reqs[j]] then inLog = true; break end
      end
      if not inLog then
        if st.ess then
          local stLvl = tonumber(st.lvl) or 1
          local isFp = string.find(string.lower(tostring(st.txt or "")), "flight path", 1, true) ~= nil
          if isFp and (stLvl + 8 < playerLevel) then
            skippable = skippable + 1
          end
        else
          skippable = skippable + 1
        end
      end
    end
  end
  return skippable, firstLvl
end

local function applyLevelCatchUp(rec, targetLevel)
  if type(rec) ~= "table" or not hasGuideDataset() then return 0 end
  local settings = rec.guide and rec.guide.settings
  if not isRouteReady(settings) then return 0 end
  local playerLevel = tonumber(targetLevel) or tonumber(rec.level) or 1
  if playerLevel < 3 then return 0 end

  local route = getApplicableSteps(settings)
  if #route == 0 then return 0 end
  local progress = rec.guide.progress

  local firstPendingIdx = nil
  for i = 1, #route do
    if not getStepStatus(progress, route[i]) then
      firstPendingIdx = i
      break
    end
  end
  if not firstPendingIdx then return 0 end
  local firstLvl = tonumber(route[firstPendingIdx].lvl) or 1
  if playerLevel < firstLvl + 2 then return 0 end

  local cutoff = math.max(1, playerLevel - 1)
  local anchorIdx = #route + 1
  for i = 1, #route do
    local st = route[i]
    if not st.path and (tonumber(st.lvl) or 1) >= cutoff then
      anchorIdx = i
      break
    end
  end
  if anchorIdx <= firstPendingIdx then return 0 end

  local effSpec = normalizeSpecForClass(settings.class, settings.spec)
  local latestEssentialTrainIdx = nil
  for i = 1, anchorIdx - 1 do
    local st = route[i]
    if st.cat == "train" and not getStepStatus(progress, st) then
      local tl = parseTrainLevelRequirement(st)
      if tl and tl <= playerLevel then
        local trInfo = getSpecTrainingForLevel(settings.class, effSpec, tl)
        if trInfo and trInfo.p == "essential" then
          latestEssentialTrainIdx = i
        end
      end
    end
  end

  local changed = 0
  for i = 1, anchorIdx - 1 do
    local st = route[i]
    if not getStepStatus(progress, st) and i ~= latestEssentialTrainIdx then
      local reqs = getStepRequiredQuests(st, settings)
      local allDone = (#reqs > 0)
      local inLog = false
      for j = 1, #reqs do
        local q = reqs[j]
        if not liveCompletedQuests[q] then allDone = false end
        if liveActiveQuests[q] then inLog = true end
      end
      if allDone then
        progress[st.id] = "done"
        changed = changed + 1
      elseif not inLog then
        if st.ess then
          local stLvl = tonumber(st.lvl) or 1
          local isFp = string.find(string.lower(tostring(st.txt or "")), "flight path", 1, true) ~= nil
          if isFp and (stLvl + 8 < playerLevel) then
            progress[st.id] = "deferred"
            changed = changed + 1
          end
        else
          progress[st.id] = "skipped"
          changed = changed + 1
        end
      end
    end
  end

  if changed > 0 then
    rec.guide.updatedAt = time()
  end
  return changed
end
local function applyLiveQuestInference(rec, catchUpFrontier)
  if not hasGuideDataset() then return 0 end
  inferRouteSettingsIfNeeded(rec)
  local settings = rec.guide.settings
  if not isRouteReady(settings) then return 0 end
  local effSpec = normalizeSpecForClass(settings.class, settings.spec)

  local route = getApplicableSteps(settings)
  if #route == 0 then return 0 end

  local progress = rec.guide.progress
  local changed = 0
  local verifiedIndices = {}
  local playerLevel = tonumber(rec.level) or 1
  local bindLocLower = string.lower(tostring(rec.bindLocation or ""))

  for idx = 1, #route do
    local step = route[idx]
    local cur = getStepStatus(progress, step)
    if cur ~= "skipped" and cur ~= "deferred" then
      local reqs = getStepRequiredQuests(step, settings)
      local verified = false
      local markDone = false

      if #reqs > 0 then
        if step.cat == "accept" then
          local ok = true
          for j = 1, #reqs do
            local q = reqs[j]
            if not liveCompletedQuests[q] and not liveActiveQuests[q] then ok = false; break end
          end
          if not ok then
            local t = extractStepQuestTitle(step)
            if t and (liveActiveQuestsByTitle[t] or liveActiveQuestsByTitle[stripQuestPartSuffix(t)] or sessionTurnedInTitles[t]) then
              ok = true
            end
          end
          if ok then markDone = true; verified = true end
        elseif step.cat == "turn-in" then
          local ok = true
          for j = 1, #reqs do
            if not liveCompletedQuests[reqs[j]] then ok = false; break end
          end
          if not ok then
            local t = extractStepQuestTitle(step)
            if t and (sessionTurnedInTitles[t] or sessionTurnedInTitles[stripQuestPartSuffix(t)]) then
              ok = true
            end
          end
          if ok then markDone = true; verified = true end
        elseif step.cat == "objectives" then
          local allTurnedIn = true
          for j = 1, #reqs do
            if not liveCompletedQuests[reqs[j]] then allTurnedIn = false; break end
          end
          if allTurnedIn then
            markDone = true; verified = true
          else
            local matchingObjs = {}
            if type(step.objs) == "table" then
              for j = 1, #step.objs do
                local o = step.objs[j]
                if o.act ~= "progress" and matchesAudience(o.aud, settings) then
                  matchingObjs[#matchingObjs + 1] = o
                end
              end
            end
            if #matchingObjs == 0 then
              local allComp = true
              for j = 1, #reqs do
                local q = reqs[j]
                local act = liveActiveQuests[q]
                if not liveCompletedQuests[q] and not (act and act.complete) then
                  allComp = false; break
                end
              end
              if allComp then markDone = true; verified = true end
            else
              local allSatisfied = true
              for j = 1, #matchingObjs do
                local o = matchingObjs[j]
                local q = o.qid
                local objOk = false
                if q and liveCompletedQuests[q] then
                  objOk = true
                elseif q then
                  local act = liveActiveQuests[q]
                  if o.act == "complete" then
                    objOk = (act and act.complete == true) or false
                  elseif o.act == "partial" then
                    objOk = isPartialObjectiveSatisfied(o, act)
                  elseif o.act == "start" then
                    objOk = (act ~= nil)
                  else
                    objOk = (act and act.complete == true) or false
                  end
                else
                  local t = normalizeQuestTitle(o.q or "")
                  local act = (t ~= "") and (liveActiveQuestsByTitle[t] or liveActiveQuestsByTitle[stripQuestPartSuffix(t)]) or nil
                  objOk = (act and act.complete == true) or (t ~= "" and sessionTurnedInTitles[t] == true) or false
                end
                if not objOk then allSatisfied = false; break end
              end
              if allSatisfied then markDone = true; verified = true end
            end
          end
        else
          local ok = true
          for j = 1, #reqs do
            if not liveCompletedQuests[reqs[j]] then ok = false; break end
          end
          if ok then markDone = true; verified = true end
        end
      else
        if step.cat == "accept" then
          local t = extractStepQuestTitle(step)
          if t and (liveActiveQuestsByTitle[t] or liveActiveQuestsByTitle[stripQuestPartSuffix(t)] or sessionTurnedInTitles[t]) then
            markDone = true; verified = true
          end
        elseif step.cat == "turn-in" then
          local t = extractStepQuestTitle(step)
          if t and (sessionTurnedInTitles[t] or sessionTurnedInTitles[stripQuestPartSuffix(t)]) then
            markDone = true; verified = true
          end
        elseif step.cat == "train" then
          local tl = parseTrainLevelRequirement(step)
          if tl and playerLevel >= tl then
            local trInfo = getSpecTrainingForLevel(settings.class, effSpec, tl)
            if trInfo and trInfo.p == "skip-visit" then
              if cur ~= "skipped" and cur ~= "done" then
                progress[step.id] = "skipped"
                changed = changed + 1
              end
            end
          end
        else
          local reqLvl = parseReachLevelRequirement(step)
          if reqLvl and playerLevel >= reqLvl then
            markDone = true
          else
            local bindTarget = parseHearthstoneBindTarget(step)
            if bindTarget and bindLocLower ~= "" and string.find(bindLocLower, bindTarget, 1, true) ~= nil then
              markDone = true
            end
          end
        end
      end

      if verified and not step.path then
        verifiedIndices[#verifiedIndices + 1] = idx
      end
      if markDone and cur ~= "done" then
        progress[step.id] = "done"
        changed = changed + 1
      end
    end
  end

  -- Continuous open-world quest frontier: auto-sweep non-quest utility steps behind verified quest progress
  local frontierIdx = nil
  for i = 1, #verifiedIndices do
    local vIdx = verifiedIndices[i]
    local prevClose = (i > 1) and ((vIdx - verifiedIndices[i - 1]) <= 40)
    local nextClose = (i < #verifiedIndices) and ((verifiedIndices[i + 1] - vIdx) <= 40)
    if vIdx <= 25 or prevClose or nextClose then
      frontierIdx = vIdx
    end
  end

  if frontierIdx then
    local frontierSec = route[frontierIdx].sec
    for idx = 1, frontierIdx - 1 do
      local step = route[idx]
      if not step.path and not getStepStatus(progress, step) then
        local reqs = getStepRequiredQuests(step, settings)
        local dist = frontierIdx - idx
        local earlierSec = (step.sec ~= frontierSec)

        if #reqs == 0 then
          local reqLvl = parseReachLevelRequirement(step)
          if not (reqLvl and playerLevel < reqLvl and not earlierSec) and dist >= 1 then
            progress[step.id] = "done"
            changed = changed + 1
          end
        else
          local isPartialOrFollow = false
          if step.cat == "objectives" and type(step.objs) == "table" then
            local hasNonProg = false
            local allSoft = true
            for j = 1, #step.objs do
              local o = step.objs[j]
              if o.act ~= "progress" and matchesAudience(o.aud, settings) then
                hasNonProg = true
                if o.act ~= "partial" and o.act ~= "follow" and o.act ~= "start" then
                  allSoft = false
                end
              end
            end
            isPartialOrFollow = hasNonProg and allSoft
          end
          if isPartialOrFollow and dist >= 1 then
            progress[step.id] = "done"
            changed = changed + 1
          else
            local anyActive = false
            for j = 1, #reqs do
              if liveActiveQuests[reqs[j]] then anyActive = true; break end
            end
            if not anyActive and (dist > 25 or (catchUpFrontier and earlierSec and dist >= 6)) then
              progress[step.id] = "skipped"
              changed = changed + 1
            end
          end
        end
      end
    end
  end

  -- Dynamic level-aware catch-up (active at Lv 12+ once dungeons & multi-zone hubs unlock):
  -- Explicit sync/catchUpFrontier triggers at +2 levels ahead; live autoSync triggers at +3 levels ahead.
  if playerLevel >= 12 then
    local activeStep = nil
    for i = 1, #route do
      if not getStepStatus(progress, route[i]) then
        activeStep = route[i]
        break
      end
    end
    if activeStep then
      local activeLvl = tonumber(activeStep.lvl) or 1
      local threshold = catchUpFrontier and 2 or 3
      if playerLevel >= activeLvl + threshold then
        local hasPrior = (next(progress) ~= nil)
        if hasPrior and pushGuideUndo then
          pushGuideUndo(rec)
        end
        local lvlSkipped = applyLevelCatchUp(rec, playerLevel)
        if lvlSkipped > 0 then
          changed = changed + lvlSkipped
          print(string.format(
            "|cFFD4A853LiteForge Guide:|r Level %d catch-up skipped %d outleveled Lv %d–%d step%s (preserved flight paths, class quests & active quests — click Undo on HUD to restore).",
            playerLevel,
            lvlSkipped,
            activeLvl,
            math.max(activeLvl, playerLevel - 2),
            lvlSkipped == 1 and "" or "s"
          ))
        end
      end
    end
  end

  if changed > 0 then
    rec.guide.updatedAt = time()
  end
  return changed
end

local refreshGuideHUD -- forward declaration
local applyStepQuestTracker -- forward declaration

local function getPlayerMapCoords()
  local curZone = (GetRealZoneText and GetRealZoneText()) or (GetZoneText and GetZoneText()) or ""
  local curSubZone = (GetSubZoneText and GetSubZoneText()) or ""
  local px, py = nil, nil
  if C_Map and C_Map.GetBestMapForUnit and C_Map.GetPlayerMapPosition then
    local okM, mapId = pcall(C_Map.GetBestMapForUnit, "player")
    if okM and mapId then
      local okP, pos = pcall(C_Map.GetPlayerMapPosition, mapId, "player")
      if okP and pos and pos.GetXY then
        local x, y = pos:GetXY()
        if type(x) == "number" and type(y) == "number" and (x > 0 or y > 0) then
          px, py = x * 100, y * 100
        end
      end
    end
  end
  return curZone, curSubZone, px, py
end

-- Automatically completes the current active non-quest step when the player performs the corresponding
-- in-game action (arriving at travel coordinates/town, binding hearthstone, opening flight map,
-- training skills, vendoring, or auto-applying quest tracker watches).
local function checkActiveStepWorldAutoProgress(triggerEvent)
  local rec = ensureCharacterRecord()
  if not rec or not hasGuideDataset() then return 0 end
  if rec.guide.hud.autoSync == false then return 0 end
  inferRouteSettingsIfNeeded(rec)
  local settings = rec.guide.settings
  if not isRouteReady(settings) then return 0 end
  local route = getApplicableSteps(settings)
  if #route == 0 then return 0 end

  local progress = rec.guide.progress
  local playerLevel = tonumber(rec.level) or 1
  local curZone, curSubZone, px, py = getPlayerMapCoords()
  local lowerZone = string.lower(curZone)
  local lowerSubZone = string.lower(curSubZone)
  local bindLoc = (GetBindLocation and GetBindLocation()) or rec.bindLocation or ""
  if bindLoc ~= "" then rec.bindLocation = bindLoc end
  local lowerBind = string.lower(bindLoc)

  local totalAdvanced = 0
  for _ = 1, 8 do
    local activeStep = nil
    for i = 1, #route do
      if not getStepStatus(progress, route[i]) then
        activeStep = route[i]
        break
      end
    end
    if not activeStep then break end

    local advancedThisPass = false
    local lowerTxt = string.lower(tostring(activeStep.txt or ""))

    -- 1. Automatic Quest Watch sync step ("Update your quest tracker.")
    if type(activeStep.track) == "table" and not (InCombatLockdown and InCombatLockdown()) then
      if applyStepQuestTracker then
        pcall(applyStepQuestTracker, activeStep, settings)
      end
      progress[activeStep.id] = "done"
      advancedThisPass = true

    -- 2. Reach level N step
    elseif parseReachLevelRequirement(activeStep) then
      local reqLvl = parseReachLevelRequirement(activeStep)
      if playerLevel >= reqLvl then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end

    -- 3. Set hearthstone step
    elseif parseHearthstoneBindTarget(activeStep) then
      local target = parseHearthstoneBindTarget(activeStep)
      if (lowerBind ~= "" and string.find(lowerBind, target, 1, true) ~= nil) or triggerEvent == "HEARTHSTONE_BOUND" then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end

    -- 4. Flight Master discovery step
    elseif (activeStep.cat == "travel" or activeStep.cat == "note")
      and string.find(lowerTxt, "flight path", 1, true) ~= nil
    then
      if triggerEvent == "TAXIMAP_OPENED" then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end

    -- 5. Class Training step (auto-skips gold-trap 'skip-visit' levels; auto-completes on trainer close)
    elseif activeStep.cat == "train" then
      local reqTrain = parseTrainLevelRequirement(activeStep)
      local effSpec = normalizeSpecForClass(settings.class, settings.spec)
      local trInfo = reqTrain and getSpecTrainingForLevel(settings.class, effSpec, reqTrain) or nil
      if reqTrain and playerLevel >= reqTrain and trInfo and trInfo.p == "skip-visit" then
        progress[activeStep.id] = "skipped"
        advancedThisPass = true
      elseif (not reqTrain or playerLevel >= reqTrain)
        and ((triggerEvent == "LEARNED_SPELL_IN_TAB" and trainerSessionOpened) or triggerEvent == "TRAINER_CLOSED")
      then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end

    -- 6. Vendor / Supplies step
    elseif activeStep.cat == "supplies" and #getStepRequiredQuests(activeStep, settings) == 0 then
      if triggerEvent == "MERCHANT_CLOSED" then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end

    -- 7. Pure Travel step (or Along-the-way 0-req travel objectives step)
    elseif activeStep.cat == "travel"
      or (activeStep.cat == "objectives" and #getStepRequiredQuests(activeStep, settings) == 0)
    then
      local arrived = false
      if px and py and type(activeStep.locs) == "table" then
        for i = 1, #activeStep.locs do
          local loc = activeStep.locs[i]
          if matchesAudience(loc.aud, settings) and loc.x and loc.y then
            if lowerZone ~= "" and lowerZone == string.lower(tostring(loc.z or "")) then
              local dx = loc.x - px
              local dy = py - loc.y
              if math.sqrt(dx * dx + dy * dy) <= 2.4 then
                arrived = true
                break
              end
            end
          end
        end
      end
      if not arrived then
        local dest = parseTravelDestination(activeStep)
        if dest then
          if (lowerSubZone ~= "" and lowerSubZone == dest)
            or (lowerZone ~= "" and lowerZone == dest)
          then
            arrived = true
          end
        end
      end
      if arrived then
        progress[activeStep.id] = "done"
        advancedThisPass = true
      end
    end

    if advancedThisPass then
      totalAdvanced = totalAdvanced + 1
      triggerEvent = nil -- consume one-shot window close event after completing its matching step
    else
      break
    end
  end

  if totalAdvanced > 0 then
    rec.guide.updatedAt = time()
    if refreshGuideHUD then
      pcall(refreshGuideHUD)
    end
  end
  return totalAdvanced
end

local function scanQuestsAndSyncGuide(forceCatchUp)
  local rec = ensureCharacterRecord()
  if not rec or not hasGuideDataset() then return 0 end

  local allQuests = LiteForgeGuideData.allQuests or {}
  local activeSaved = {}
  liveCompletedQuests = {}
  liveActiveQuests = {}
  liveActiveQuestsByTitle = {}

  -- 1. Preserve previously recorded completed quests monotonically + current session turn-ins
  if type(rec.quests) == "table" and type(rec.quests.completedCsv) == "string" and rec.quests.completedCsv ~= "" then
    for tok in string.gmatch(rec.quests.completedCsv, "(%d+)") do
      local qid = tonumber(tok)
      if qid and qid > 0 then
        liveCompletedQuests[qid] = true
      end
    end
  end
  for qid in pairs(sessionTurnedInQuests) do
    liveCompletedQuests[qid] = true
  end
  if GetQuestsCompleted then
    local ok, tbl = pcall(GetQuestsCompleted)
    if ok and type(tbl) == "table" then
      for k, v in pairs(tbl) do
        local qid = tonumber(k)
        if qid and qid > 0 and v then
          liveCompletedQuests[qid] = true
        end
      end
    end
  end

  -- 2. Directly inspect the player's live Quest Log (captures titles & custom Forever quest IDs)
  if GetNumQuestLogEntries and GetQuestLogTitle then
    local okNum, numEntries = pcall(GetNumQuestLogEntries)
    if okNum and type(numEntries) == "number" and numEntries > 0 then
      for i = 1, numEntries do
        local okT, title, _, _, isHeader, _, isComp, _, qid = pcall(GetQuestLogTitle, i)
        if okT and not isHeader and type(qid) == "number" and qid > 0 and not liveCompletedQuests[qid] then
          local info = queryActiveQuestObjectives(qid, i, isComp)
          info.title = title
          liveActiveQuests[qid] = info
          if type(title) == "string" and title ~= "" then
            local nt = normalizeQuestTitle(title)
            if nt ~= "" then
              liveActiveQuestsByTitle[nt] = info
            end
          end
        end
      end
    end
  elseif C_QuestLog and C_QuestLog.GetNumQuestLogEntries and C_QuestLog.GetInfo then
    local okNum, numEntries = pcall(C_QuestLog.GetNumQuestLogEntries)
    if okNum and type(numEntries) == "number" and numEntries > 0 then
      for i = 1, numEntries do
        local okI, qinfo = pcall(C_QuestLog.GetInfo, i)
        if okI and type(qinfo) == "table" and not qinfo.isHeader and type(qinfo.questID) == "number" and qinfo.questID > 0 then
          local qid = qinfo.questID
          if not liveCompletedQuests[qid] then
            local info = queryActiveQuestObjectives(qid)
            info.title = qinfo.title
            liveActiveQuests[qid] = info
            if type(qinfo.title) == "string" and qinfo.title ~= "" then
              local nt = normalizeQuestTitle(qinfo.title)
              if nt ~= "" then
                liveActiveQuestsByTitle[nt] = info
              end
            end
          end
        end
      end
    end
  end

  -- 3. Check all guide quest IDs against server completion flags & log presence
  for i = 1, #allQuests do
    local qid = allQuests[i]
    if liveCompletedQuests[qid] or isQuestCompletedOnServer(qid) then
      liveCompletedQuests[qid] = true
      liveActiveQuests[qid] = nil
    elseif not liveActiveQuests[qid] and isQuestInPlayerLog(qid) then
      liveActiveQuests[qid] = queryActiveQuestObjectives(qid)
    end
  end

  local completedNums = {}
  for qid in pairs(liveCompletedQuests) do
    if type(qid) == "number" and qid > 0 then
      completedNums[#completedNums + 1] = qid
    end
  end
  table.sort(completedNums)
  local completedList = {}
  for i = 1, #completedNums do
    completedList[i] = tostring(completedNums[i])
  end

  for qid, info in pairs(liveActiveQuests) do
    activeSaved[tostring(qid)] = {
      complete = info.complete,
      text = (info.text ~= "" and info.text) or nil,
    }
  end

  rec.quests = {
    completedCsv = table.concat(completedList, ","),
    active = activeSaved,
  }

  local changed = 0
  local firstSync = (next(rec.guide.progress) == nil) and (#completedList > 0)
  if forceCatchUp or firstSync or rec.guide.hud.autoSync ~= false then
    changed = applyLiveQuestInference(rec, forceCatchUp or firstSync)
    changed = changed + checkActiveStepWorldAutoProgress(nil)
  else
    inferRouteSettingsIfNeeded(rec)
  end

  if refreshGuideHUD then
    pcall(refreshGuideHUD)
  end
  return changed
end

local function ensureGuideFieldsOnRecord(rec)
  if type(rec) ~= "table" then return nil end
  if type(rec.guide) ~= "table" then
    rec.guide = { progress = {}, stepNotes = {}, history = {}, hud = {} }
  end
  if type(rec.guide.progress) ~= "table" then rec.guide.progress = {} end
  if type(rec.guide.stepNotes) ~= "table" then rec.guide.stepNotes = {} end
  if type(rec.guide.history) ~= "table" then rec.guide.history = {} end
  if type(rec.guide.hud) ~= "table" then rec.guide.hud = {} end
  return rec
end

local function getTrackedCharactersList()
  local playerRec, _, playerKey = ensureCharacterRecord()
  local list = {}
  if type(LiteForgeCompanionDB) == "table" and type(LiteForgeCompanionDB.characters) == "table" then
    for k, rec in pairs(LiteForgeCompanionDB.characters) do
      if type(rec) == "table" and type(rec.name) == "string" and rec.name ~= "" and rec.name ~= "Unknown" then
        ensureGuideFieldsOnRecord(rec)
        list[#list + 1] = {
          key = k,
          rec = rec,
          isPlayer = (k == playerKey),
          lastSeen = tonumber(rec.lastSeen) or 0,
        }
      end
    end
  end
  table.sort(list, function(a, b)
    if a.isPlayer ~= b.isPlayer then return a.isPlayer end
    if a.lastSeen ~= b.lastSeen then return a.lastSeen > b.lastSeen end
    return string.lower(a.rec.name or "") < string.lower(b.rec.name or "")
  end)
  return list, playerRec, playerKey
end

local function getViewedCharacterRecord()
  local playerRec, _, playerKey = ensureCharacterRecord()
  if viewedCharKey and viewedCharKey ~= playerKey
    and type(LiteForgeCompanionDB) == "table"
    and type(LiteForgeCompanionDB.characters) == "table"
    and type(LiteForgeCompanionDB.characters[viewedCharKey]) == "table"
  then
    local vRec = ensureGuideFieldsOnRecord(LiteForgeCompanionDB.characters[viewedCharKey])
    return vRec, false, viewedCharKey, playerRec
  end
  viewedCharKey = nil
  return playerRec, true, playerKey, playerRec
end

pushGuideUndo = function(rec)
  if type(rec.guide.history) ~= "table" then rec.guide.history = {} end
  local snap = {}
  for k, v in pairs(rec.guide.progress) do snap[k] = v end
  table.insert(rec.guide.history, snap)
  if #rec.guide.history > HISTORY_LIMIT then
    table.remove(rec.guide.history, 1)
  end
end

local function setGuideStepManual(stepId, newStatus)
  local rec = getViewedCharacterRecord()
  if not rec or not stepId then return end
  ensureStepLookups()
  local step = cachedStepById and cachedStepById[stepId]
  pushGuideUndo(rec)
  if newStatus == nil then
    rec.guide.progress[stepId] = nil
    if step and type(step.from) == "table" then
      for i = 1, #step.from do
        rec.guide.progress[step.from[i]] = nil
      end
    end
  else
    rec.guide.progress[stepId] = newStatus
  end
  rec.guide.updatedAt = time()
  if refreshGuideHUD then pcall(refreshGuideHUD) end
end

local function undoGuideStepManual()
  local rec = getViewedCharacterRecord()
  if not rec or type(rec.guide.history) ~= "table" or #rec.guide.history == 0 then return end
  local prev = table.remove(rec.guide.history)
  rec.guide.progress = prev or {}
  rec.guide.updatedAt = time()
  if refreshGuideHUD then pcall(refreshGuideHUD) end
end

applyStepQuestTracker = function(step, settings)
  if type(step) ~= "table" or type(step.track) ~= "table" then return 0 end
  local targetQuests = nil
  for i = 1, #step.track do
    local v = step.track[i]
    if matchesAudience(v.aud, settings) then
      targetQuests = v.q
      break
    end
  end
  if type(targetQuests) ~= "table" then return 0 end

  local trackedCount = 0
  if C_QuestLog and C_QuestLog.GetNumQuestWatches and C_QuestLog.RemoveQuestWatch and C_QuestLog.AddQuestWatch then
    pcall(function()
      for i = C_QuestLog.GetNumQuestWatches(), 1, -1 do
        local qid = C_QuestLog.GetQuestIDForQuestWatchIndex and C_QuestLog.GetQuestIDForQuestWatchIndex(i)
        if qid then C_QuestLog.RemoveQuestWatch(qid) end
      end
      for i = 1, #targetQuests do
        local qid = targetQuests[i].id
        if C_QuestLog.IsOnQuest and C_QuestLog.IsOnQuest(qid) then
          C_QuestLog.AddQuestWatch(qid)
          trackedCount = trackedCount + 1
        end
      end
    end)
  elseif GetNumQuestWatches and RemoveQuestWatch and AddQuestWatch and GetQuestLogIndexByID then
    pcall(function()
      for i = GetNumQuestWatches(), 1, -1 do
        local logIdx = GetQuestIndexForWatch and GetQuestIndexForWatch(i)
        if logIdx then RemoveQuestWatch(logIdx) end
      end
      for i = 1, #targetQuests do
        local logIdx = GetQuestLogIndexByID(targetQuests[i].id)
        if logIdx and logIdx > 0 then
          AddQuestWatch(logIdx)
          trackedCount = trackedCount + 1
        end
      end
    end)
  end
  return trackedCount
end

local function setInGameWaypoint(loc)
  if type(loc) ~= "table" or not loc.x or not loc.y then return end
  local title = (loc.n or "Guide Target") .. " (" .. tostring(loc.z or "") .. ")"
  local placed = false

  -- 1. TomTom integration if installed
  if TomTom and TomTom.AddWaypoint and C_Map and C_Map.GetBestMapForUnit then
    pcall(function()
      local mapId = C_Map.GetBestMapForUnit("player")
      if mapId then
        TomTom:AddWaypoint(mapId, loc.x / 100, loc.y / 100, { title = title, from = "LiteForge" })
        placed = true
      end
    end)
  end

  -- 2. Native Blizzard Map Pin & SuperTrack if available
  if C_Map and C_Map.SetUserWaypoint and UiMapPoint and UiMapPoint.CreateFromCoordinates then
    pcall(function()
      local mapId = C_Map.GetBestMapForUnit and C_Map.GetBestMapForUnit("player")
      if mapId then
        local pt = UiMapPoint.CreateFromCoordinates(mapId, loc.x / 100, loc.y / 100)
        C_Map.SetUserWaypoint(pt)
        if C_SuperTrack and C_SuperTrack.SetSuperTrackedUserWaypoint then
          C_SuperTrack.SetSuperTrackedUserWaypoint(true)
        end
        placed = true
      end
    end)
  end

  print(string.format(
    "|cFFD4A853LiteForge Guide:|r %s — %s (|cFF5CAEF5%.1f, %.1f|r)%s",
    tostring(loc.n or "Location"),
    tostring(loc.z or ""),
    loc.x,
    loc.y,
    placed and " [Map Pin Set]" or ""
  ))
end

-- ============================================================================
-- 4. In-Game Leveling Guide HUD & Minimap Button
-- ============================================================================

local hudFrame = nil
local showRouteDrawer = false
local showDeferredDrawer = false
local showCharDrawer = false
local showBuildDrawer = false
local activePrimaryLoc = nil

local function triggerManualLevelCatchUp()
  local rec, isPlayer = getViewedCharacterRecord()
  if not rec then return end
  pushGuideUndo(rec)
  local n = applyLevelCatchUp(rec, rec.level)
  if n > 0 then
    print(string.format(
      "|cFFD4A853LiteForge Guide:|r Caught up to Level %d — skipped %d outleveled filler step%s (preserved flight paths, class quests & active log quests; click Undo to restore).",
      tonumber(rec.level) or 1,
      n,
      n == 1 and "" or "s"
    ))
  else
    print("|cFFD4A853LiteForge Guide:|r Your route is already aligned with your character level.")
  end
  if isPlayer then
    checkActiveStepWorldAutoProgress(nil)
  end
  if refreshGuideHUD then pcall(refreshGuideHUD) end
end

local function setSolidTex(tex, r, g, b, a)
  if tex.SetColorTexture then
    tex:SetColorTexture(r, g, b, a or 1)
  else
    tex:SetTexture(r, g, b, a or 1)
  end
end

local function makeBorderedBox(parent, bgR, bgG, bgB, bgA, brR, brG, brB, brA)
  local box = CreateFrame("Frame", nil, parent)
  local bg = box:CreateTexture(nil, "BACKGROUND")
  bg:SetAllPoints()
  setSolidTex(bg, bgR, bgG, bgB, bgA)
  box.bg = bg

  local top = box:CreateTexture(nil, "BORDER")
  top:SetPoint("TOPLEFT", 0, 0); top:SetPoint("TOPRIGHT", 0, 0); top:SetHeight(1)
  setSolidTex(top, brR, brG, brB, brA)
  local bot = box:CreateTexture(nil, "BORDER")
  bot:SetPoint("BOTTOMLEFT", 0, 0); bot:SetPoint("BOTTOMRIGHT", 0, 0); bot:SetHeight(1)
  setSolidTex(bot, brR, brG, brB, brA)
  local left = box:CreateTexture(nil, "BORDER")
  left:SetPoint("TOPLEFT", 0, 0); left:SetPoint("BOTTOMLEFT", 0, 0); left:SetWidth(1)
  setSolidTex(left, brR, brG, brB, brA)
  local right = box:CreateTexture(nil, "BORDER")
  right:SetPoint("TOPRIGHT", 0, 0); right:SetPoint("BOTTOMRIGHT", 0, 0); right:SetWidth(1)
  setSolidTex(right, brR, brG, brB, brA)
  box.setBorderColor = function(r, g, b, a)
    setSolidTex(top, r, g, b, a); setSolidTex(bot, r, g, b, a)
    setSolidTex(left, r, g, b, a); setSolidTex(right, r, g, b, a)
  end
  return box
end

local function makeFlatButton(parent, label, width, height, accent)
  local btn = CreateFrame("Button", nil, parent)
  btn:SetSize(width, height)
  local bg = btn:CreateTexture(nil, "BACKGROUND")
  bg:SetAllPoints()
  local baseR, baseG, baseB = 0.13, 0.15, 0.20
  local hovR, hovG, hovB = 0.20, 0.23, 0.30
  if accent == "gold" then
    baseR, baseG, baseB = 0.72, 0.54, 0.18
    hovR, hovG, hovB = 0.85, 0.65, 0.24
  elseif accent == "green" then
    baseR, baseG, baseB = 0.15, 0.48, 0.30
    hovR, hovG, hovB = 0.20, 0.60, 0.38
  elseif accent == "indigo" then
    baseR, baseG, baseB = 0.26, 0.30, 0.58
    hovR, hovG, hovB = 0.34, 0.40, 0.74
  end
  setSolidTex(bg, baseR, baseG, baseB, 0.95)
  btn.bg = bg

  local fs = btn:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  fs:SetPoint("CENTER", 0, 0)
  fs:SetText(label)
  btn.label = fs

  btn:SetScript("OnEnter", function()
    setSolidTex(bg, hovR, hovG, hovB, 1)
  end)
  btn:SetScript("OnLeave", function()
    if btn.isSelected then
      setSolidTex(bg, 0.76, 0.58, 0.22, 1)
    else
      setSolidTex(bg, baseR, baseG, baseB, 0.95)
    end
  end)
  btn.setSelected = function(sel)
    btn.isSelected = sel
    if sel then
      setSolidTex(bg, 0.76, 0.58, 0.22, 1)
    else
      setSolidTex(bg, baseR, baseG, baseB, 0.95)
    end
  end
  return btn
end

local ARROWS = { "↑", "↖", "←", "↙", "↓", "↘", "→", "↗" }

local function formatLiveDirection(loc)
  if type(loc) ~= "table" then return "" end
  local base = tostring(loc.n or "Location") .. " — " .. tostring(loc.z or "")
  if loc.x and loc.y then
    base = base .. string.format(" (%.1f, %.1f)", loc.x, loc.y)
  end
  if not loc.x or not loc.y then
    return base
  end

  local curZone = (GetRealZoneText and GetRealZoneText()) or (GetZoneText and GetZoneText()) or ""
  if curZone == "" or string.lower(curZone) ~= string.lower(tostring(loc.z or "")) then
    return base
  end

  if C_Map and C_Map.GetBestMapForUnit and C_Map.GetPlayerMapPosition then
    local okM, mapId = pcall(C_Map.GetBestMapForUnit, "player")
    if okM and mapId then
      local okP, pos = pcall(C_Map.GetPlayerMapPosition, mapId, "player")
      if okP and pos and pos.GetXY then
        local px, py = pos:GetXY()
        if type(px) == "number" and type(py) == "number" and (px > 0 or py > 0) then
          local dx = loc.x - (px * 100)
          local dy = (py * 100) - loc.y -- North is positive
          local dist = math.sqrt(dx * dx + dy * dy)
          local arrow = ""
          if GetPlayerFacing then
            local facing = GetPlayerFacing()
            if type(facing) == "number" then
              local worldAngle = atan2(-dx, dy)
              local rel = (worldAngle - facing) % (2 * math.pi)
              local sector = math.floor((rel + (math.pi / 8)) / (math.pi / 4)) % 8
              arrow = ARROWS[sector + 1] .. " "
            end
          end
          if dist < 1.2 then
            return "|cFF42C77A● Here|r · " .. base
          else
            return string.format("|cFFD4A853%s%.1f|r · %s", arrow, dist, base)
          end
        end
      end
    end
  end

  return base
end

local function createGuideHUD()
  if hudFrame then return hudFrame end

  local W = 338
  local f = makeBorderedBox(UIParent, 0.06, 0.07, 0.10, 0.94, 0.83, 0.66, 0.33, 0.45)
  f:SetWidth(W)
  f:SetHeight(240)
  f:SetFrameStrata("MEDIUM")
  f:SetClampedToScreen(true)
  f:SetMovable(true)
  f:EnableMouse(true)
  f:RegisterForDrag("LeftButton")

  f:SetScript("OnDragStart", function(self)
    local rec = ensureCharacterRecord()
    if rec and rec.guide.hud.locked then return end
    self:StartMoving()
  end)
  f:SetScript("OnDragStop", function(self)
    self:StopMovingOrSizing()
    local rec = ensureCharacterRecord()
    if rec then
      local pt, _, relPt, xOfs, yOfs = self:GetPoint(1)
      rec.guide.hud.point = pt
      rec.guide.hud.relPoint = relPt
      rec.guide.hud.x = math.floor((xOfs or 0) + 0.5)
      rec.guide.hud.y = math.floor((yOfs or 0) + 0.5)
    end
  end)

  -- Header Bar
  local hdr = CreateFrame("Frame", nil, f)
  hdr:SetPoint("TOPLEFT", 1, -1)
  hdr:SetPoint("TOPRIGHT", -1, -1)
  hdr:SetHeight(28)
  local hdrBg = hdr:CreateTexture(nil, "BACKGROUND")
  hdrBg:SetAllPoints()
  setSolidTex(hdrBg, 0.10, 0.11, 0.16, 0.98)

  local titleFs = hdr:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall")
  titleFs:SetPoint("LEFT", 8, 0)
  titleFs:SetText("|cFFD4A853LF|r |cFFFFFFFFGuide|r")
  f.titleFs = titleFs

  local progFs = hdr:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  progFs:SetPoint("LEFT", titleFs, "RIGHT", 6, 0)
  progFs:SetTextColor(0.68, 0.72, 0.82)
  f.progFs = progFs

  local closeBtn = makeFlatButton(hdr, "×", 20, 20)
  closeBtn:SetPoint("RIGHT", -4, 0)
  closeBtn:SetScript("OnClick", function()
    local rec = ensureCharacterRecord()
    if rec then rec.guide.hud.shown = false end
    f:Hide()
  end)

  local minBtn = makeFlatButton(hdr, "–", 20, 20)
  minBtn:SetPoint("RIGHT", closeBtn, "LEFT", -3, 0)
  minBtn:SetScript("OnClick", function()
    local rec = ensureCharacterRecord()
    if rec then
      rec.guide.hud.collapsed = not rec.guide.hud.collapsed
      refreshGuideHUD()
    end
  end)
  f.minBtn = minBtn

  local syncBtn = makeFlatButton(hdr, "↻", 22, 20, "indigo")
  syncBtn:SetPoint("RIGHT", minBtn, "LEFT", -3, 0)
  syncBtn:SetScript("OnClick", function()
    local n = scanQuestsAndSyncGuide(true)
    print(string.format("|cFFD4A853LiteForge Guide:|r Synced quest history (%d step%s updated).", n, n == 1 and "" or "s"))
  end)

  local laterBtn = makeFlatButton(hdr, "Later (0)", 54, 20)
  laterBtn:SetPoint("RIGHT", syncBtn, "LEFT", -3, 0)
  laterBtn:SetScript("OnClick", function()
    showDeferredDrawer = not showDeferredDrawer
    if showDeferredDrawer then
      showRouteDrawer = false
      showCharDrawer = false
      showBuildDrawer = false
    end
    refreshGuideHUD()
  end)
  f.laterBtn = laterBtn

  local routeBtn = makeFlatButton(hdr, "Route", 40, 20)
  routeBtn:SetPoint("RIGHT", laterBtn, "LEFT", -3, 0)
  routeBtn:SetScript("OnClick", function()
    showRouteDrawer = not showRouteDrawer
    if showRouteDrawer then
      showDeferredDrawer = false
      showCharDrawer = false
      showBuildDrawer = false
    end
    refreshGuideHUD()
  end)
  f.routeBtn = routeBtn

  local buildBtn = makeFlatButton(hdr, "Build", 38, 20)
  buildBtn:SetPoint("RIGHT", routeBtn, "LEFT", -3, 0)
  buildBtn:SetScript("OnClick", function()
    showBuildDrawer = not showBuildDrawer
    if showBuildDrawer then
      showRouteDrawer = false
      showDeferredDrawer = false
      showCharDrawer = false
    end
    refreshGuideHUD()
  end)
  f.buildBtn = buildBtn

  -- Thin Progress Bar
  local barBg = f:CreateTexture(nil, "ARTWORK")
  barBg:SetPoint("TOPLEFT", 1, -29)
  barBg:SetPoint("TOPRIGHT", -1, -29)
  barBg:SetHeight(3)
  setSolidTex(barBg, 0.14, 0.16, 0.22, 1)

  local barFill = f:CreateTexture(nil, "OVERLAY")
  barFill:SetPoint("TOPLEFT", 1, -29)
  barFill:SetHeight(3)
  barFill:SetWidth(1)
  setSolidTex(barFill, 0.83, 0.66, 0.33, 1)
  f.barFill = barFill

  -- Body container (hidden when collapsed)
  local body = CreateFrame("Frame", nil, f)
  body:SetPoint("TOPLEFT", 8, -38)
  body:SetPoint("TOPRIGHT", -8, -38)
  body:SetHeight(180)
  f.body = body

  -- Addon-Tracked Character Select Bar + Drawer
  local charBar = makeBorderedBox(body, 0.08, 0.09, 0.13, 0.96, 0.22, 0.25, 0.34, 0.85)
  charBar:SetPoint("TOPLEFT", 0, 0)
  charBar:SetPoint("TOPRIGHT", 0, 0)
  charBar:SetHeight(22)
  f.charBar = charBar

  local charSwitchBtn = makeFlatButton(charBar, "Chars (1) ▾", 78, 18, "indigo")
  charSwitchBtn:SetPoint("RIGHT", -3, 0)
  charSwitchBtn:SetScript("OnClick", function()
    showCharDrawer = not showCharDrawer
    if showCharDrawer then
      showRouteDrawer = false
      showDeferredDrawer = false
      showBuildDrawer = false
    end
    refreshGuideHUD()
  end)
  f.charSwitchBtn = charSwitchBtn

  local charBarFs = charBar:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  charBarFs:SetPoint("LEFT", 7, 0)
  charBarFs:SetPoint("RIGHT", charSwitchBtn, "LEFT", -6, 0)
  charBarFs:SetJustifyH("LEFT")
  charBarFs:SetWordWrap(false)
  f.charBarFs = charBarFs

  local cDrawer = makeBorderedBox(body, 0.09, 0.10, 0.14, 0.98, 0.25, 0.28, 0.38, 0.85)
  cDrawer:SetPoint("TOPLEFT", 0, -26)
  cDrawer:SetPoint("TOPRIGHT", 0, -26)
  cDrawer:SetHeight(60)
  f.cDrawer = cDrawer
  f.charRows = {}
  for i = 1, 6 do
    local cRow = makeFlatButton(cDrawer, "", W - 28, 20)
    cRow:SetPoint("TOPLEFT", 6, -5 - (i - 1) * 22)
    cRow:SetPoint("TOPRIGHT", -6, -5 - (i - 1) * 22)
    cRow.label:ClearAllPoints()
    cRow.label:SetPoint("LEFT", 7, 0)
    cRow.label:SetPoint("RIGHT", -7, 0)
    cRow.label:SetJustifyH("LEFT")
    cRow.label:SetWordWrap(false)
    f.charRows[i] = cRow
  end

  -- Route Setup Drawer
  local rDrawer = makeBorderedBox(body, 0.09, 0.10, 0.14, 0.98, 0.25, 0.28, 0.38, 0.8)
  rDrawer:SetPoint("TOPLEFT", 0, -26)
  rDrawer:SetPoint("TOPRIGHT", 0, -26)
  rDrawer:SetHeight(76)
  f.rDrawer = rDrawer

  local rLbl = rDrawer:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  rLbl:SetPoint("TOPLEFT", 8, -6)
  rLbl:SetText("|cFFD4A853Route Setup|r (1–6 Race; 6–60 Route & Leveling Spec)")

  f.raceButtons = {}
  local raceOrder = { { "tauren", "Tauren" }, { "orc", "Orc" }, { "troll", "Troll" }, { "undead", "Undead" }, { "skyborne", "Skyborne" } }
  for i = 1, #raceOrder do
    local rk, rl = raceOrder[i][1], raceOrder[i][2]
    local rb = makeFlatButton(rDrawer, rl, 58, 20)
    rb:SetPoint("TOPLEFT", 8 + (i - 1) * 61, -24)
    rb:SetScript("OnClick", function()
      local rec, isPlayer = getViewedCharacterRecord()
      if not rec then return end
      local cls = string.lower(tostring(rec.class or ""))
      if not RACE_CLASSES[rk][cls] then
        for validCls in pairs(RACE_CLASSES[rk]) do cls = validCls; break end
      end
      local st = (rec.guide.settings and (rec.guide.settings.start == "tauren" or rec.guide.settings.start == "durotar") and rec.guide.settings.start)
        or ((rk == "tauren" or rk == "skyborne") and "tauren" or "durotar")
      local sp = normalizeSpecForClass(cls, rec.guide.settings and rec.guide.settings.spec)
      rec.guide.settings = { race = rk, class = cls, start = st, spec = sp }
      rec.guide.updatedAt = time()
      if isPlayer then
        scanQuestsAndSyncGuide(false)
      else
        refreshGuideHUD()
      end
    end)
    f.raceButtons[rk] = rb
  end

  local startLbl = rDrawer:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  startLbl:SetPoint("TOPLEFT", 8, -51)
  startLbl:SetText("6+ Route:")

  f.startButtons = {}
  local startOrder = { { "tauren", "Mulgore" }, { "durotar", "Durotar" } }
  for i = 1, #startOrder do
    local sk, sl = startOrder[i][1], startOrder[i][2]
    local sb = makeFlatButton(rDrawer, sl, 74, 20)
    sb:SetPoint("TOPLEFT", 68 + (i - 1) * 78, -49)
    sb:SetScript("OnClick", function()
      local rec, isPlayer = getViewedCharacterRecord()
      if not rec then return end
      inferRouteSettingsIfNeeded(rec)
      if type(rec.guide.settings) ~= "table" then
        local rk = rec.raceKey or "orc"
        local cl = string.lower(tostring(rec.class or "warrior"))
        if not (RACE_CLASSES[rk] and RACE_CLASSES[rk][cl]) then rk = "orc"; cl = "warrior" end
        rec.guide.settings = { race = rk, class = cl, start = sk, spec = normalizeSpecForClass(cl, nil) }
      else
        rec.guide.settings.start = sk
      end
      rec.guide.updatedAt = time()
      showRouteDrawer = false
      if isPlayer then
        scanQuestsAndSyncGuide(false)
      else
        refreshGuideHUD()
      end
    end)
    f.startButtons[sk] = sb
  end

  local autoBtn = makeFlatButton(rDrawer, "Auto: ON", 80, 20)
  autoBtn:SetPoint("TOPRIGHT", -8, -49)
  autoBtn:SetScript("OnClick", function()
    local playerRec = ensureCharacterRecord()
    if not playerRec then return end
    playerRec.guide.hud.autoSync = not (playerRec.guide.hud.autoSync ~= false)
    if playerRec.guide.hud.autoSync ~= false then
      scanQuestsAndSyncGuide(false)
    else
      refreshGuideHUD()
    end
  end)
  f.autoBtn = autoBtn

  local specLbl = rDrawer:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  specLbl:SetPoint("TOPLEFT", 8, -76)
  specLbl:SetText("Spec:")
  f.rSpecLbl = specLbl

  f.rSpecBtn1 = makeFlatButton(rDrawer, "Arms (2H)", 118, 20)
  f.rSpecBtn1:SetPoint("TOPLEFT", 68, -74)
  f.rSpecBtn2 = makeFlatButton(rDrawer, "Prot (Shield)", 118, 20)
  f.rSpecBtn2:SetPoint("TOPLEFT", 192, -74)

  -- Class Build, Talents & Gold-Saver Skill Plan Drawer
  local bDrawer = makeBorderedBox(body, 0.09, 0.10, 0.14, 0.98, 0.42, 0.34, 0.68, 0.85)
  bDrawer:SetPoint("TOPLEFT", 0, -26)
  bDrawer:SetPoint("TOPRIGHT", 0, -26)
  bDrawer:SetHeight(110)
  f.bDrawer = bDrawer

  local bText = bDrawer:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  bText:SetPoint("TOPLEFT", 8, -7)
  bText:SetWidth(W - 32)
  bText:SetJustifyH("LEFT")
  bText:SetWordWrap(true)
  f.bText = bText

  f.bSpecBtn1 = makeFlatButton(bDrawer, "Arms (2H)", 144, 19)
  f.bSpecBtn2 = makeFlatButton(bDrawer, "Prot (Shield)", 144, 19)

  -- Deferred ("Do Later") Drawer
  local dDrawer = makeBorderedBox(body, 0.09, 0.10, 0.14, 0.98, 0.25, 0.28, 0.38, 0.8)
  dDrawer:SetPoint("TOPLEFT", 0, 0)
  dDrawer:SetPoint("TOPRIGHT", 0, 0)
  dDrawer:SetHeight(110)
  f.dDrawer = dDrawer
  f.deferredRows = {}
  for i = 1, 5 do
    local row = CreateFrame("Frame", nil, dDrawer)
    row:SetHeight(20)
    row:SetPoint("TOPLEFT", 6, -6 - (i - 1) * 21)
    row:SetPoint("TOPRIGHT", -6, -6 - (i - 1) * 21)
    local rText = row:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    rText:SetPoint("LEFT", 0, 0)
    rText:SetWidth(200)
    rText:SetJustifyH("LEFT")
    rText:SetWordWrap(false)
    row.text = rText

    local skipB = makeFlatButton(row, "Skip", 34, 18)
    skipB:SetPoint("RIGHT", 0, 0)
    row.skipBtn = skipB

    local doneB = makeFlatButton(row, "✓", 24, 18, "green")
    doneB:SetPoint("RIGHT", skipB, "LEFT", -3, 0)
    row.doneBtn = doneB

    local resB = makeFlatButton(row, "Resume", 50, 18, "gold")
    resB:SetPoint("RIGHT", doneB, "LEFT", -3, 0)
    row.resBtn = resB

    f.deferredRows[i] = row
  end
  local dEmpty = dDrawer:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  dEmpty:SetPoint("CENTER", 0, 0)
  dEmpty:SetTextColor(0.6, 0.64, 0.72)
  dEmpty:SetText("No steps in Do Later.")
  f.dEmpty = dEmpty

  -- Active "WHAT'S NEXT" Step Card
  local card = makeBorderedBox(body, 0.09, 0.11, 0.15, 0.98, 0.83, 0.66, 0.33, 0.55)
  card:SetPoint("LEFT", 0, 0)
  card:SetPoint("RIGHT", 0, 0)
  f.card = card

  local catPill = CreateFrame("Frame", nil, card)
  catPill:SetPoint("TOPLEFT", 8, -8)
  catPill:SetSize(74, 16)
  local catBg = catPill:CreateTexture(nil, "BACKGROUND")
  catBg:SetAllPoints()
  catPill.bg = catBg
  local catFs = catPill:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  catFs:SetPoint("CENTER", 0, 0)
  catPill.fs = catFs
  f.catPill = catPill

  local secFs = card:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  secFs:SetPoint("LEFT", catPill, "RIGHT", 6, 0)
  secFs:SetPoint("RIGHT", -8, 0)
  secFs:SetJustifyH("LEFT")
  secFs:SetWordWrap(false)
  secFs:SetTextColor(0.64, 0.68, 0.78)
  f.secFs = secFs

  local mainFs = card:CreateFontString(nil, "OVERLAY", "GameFontHighlight")
  mainFs:SetPoint("TOPLEFT", 8, -30)
  mainFs:SetWidth(W - 32)
  mainFs:SetJustifyH("LEFT")
  mainFs:SetWordWrap(true)
  f.mainFs = mainFs

  local objFs = card:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  objFs:SetWidth(W - 32)
  objFs:SetJustifyH("LEFT")
  objFs:SetWordWrap(true)
  f.objFs = objFs

  local locBtn = CreateFrame("Button", nil, card)
  locBtn:SetHeight(18)
  locBtn:SetWidth(W - 32)
  local locFs = locBtn:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  locFs:SetPoint("LEFT", 0, 0)
  locFs:SetWidth(W - 68)
  locFs:SetJustifyH("LEFT")
  locFs:SetWordWrap(false)
  locFs:SetTextColor(0.45, 0.74, 0.98)
  f.locFs = locFs

  local pinBadge = makeFlatButton(locBtn, "Pin", 32, 16, "indigo")
  pinBadge:SetPoint("RIGHT", 0, 0)
  pinBadge:SetScript("OnClick", function()
    if activePrimaryLoc then setInGameWaypoint(activePrimaryLoc) end
  end)
  locBtn:SetScript("OnClick", function()
    if activePrimaryLoc then setInGameWaypoint(activePrimaryLoc) end
  end)
  f.locBtn = locBtn

  local trackBtn = makeFlatButton(card, "Sync Quest Tracker", W - 32, 20, "indigo")
  f.trackBtn = trackBtn

  local catchUpBtn = makeFlatButton(card, "⚡ Catch Up to Level", W - 32, 20, "gold")
  catchUpBtn:SetScript("OnClick", triggerManualLevelCatchUp)
  f.catchUpBtn = catchUpBtn

  -- Action Buttons inside Active Card
  local actRow = CreateFrame("Frame", nil, card)
  actRow:SetHeight(22)
  actRow:SetPoint("BOTTOMLEFT", 8, 8)
  actRow:SetPoint("BOTTOMRIGHT", -8, 8)
  f.actRow = actRow

  local undoB = makeFlatButton(actRow, "↶ Undo", 54, 20)
  undoB:SetPoint("LEFT", 0, 0)
  undoB:SetScript("OnClick", undoGuideStepManual)
  f.undoBtn = undoB

  local compB = makeFlatButton(actRow, "✓ Complete", 104, 20, "green")
  compB:SetPoint("LEFT", undoB, "RIGHT", 5, 0)
  f.compBtn = compB

  local deferB = makeFlatButton(actRow, "Do Later", 72, 20)
  deferB:SetPoint("LEFT", compB, "RIGHT", 5, 0)
  f.deferBtn = deferB

  local skipActB = makeFlatButton(actRow, "Skip", 58, 20)
  skipActB:SetPoint("RIGHT", 0, 0)
  f.skipBtn = skipActB

  -- Upcoming Preview ("UP NEXT")
  f.upNextRows = {}
  for i = 1, 2 do
    local uRow = makeBorderedBox(body, 0.08, 0.09, 0.13, 0.92, 0.18, 0.20, 0.28, 0.7)
    uRow:SetHeight(24)
    uRow:SetPoint("LEFT", 0, 0)
    uRow:SetPoint("RIGHT", 0, 0)
    local uCheck = makeFlatButton(uRow, "✓", 20, 18)
    uCheck:SetPoint("RIGHT", -4, 0)
    uRow.checkBtn = uCheck

    local uFs = uRow:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    uFs:SetPoint("LEFT", 6, 0)
    uFs:SetPoint("RIGHT", uCheck, "LEFT", -4, 0)
    uFs:SetJustifyH("LEFT")
    uFs:SetWordWrap(false)
    uFs:SetTextColor(0.75, 0.78, 0.86)
    uRow.fs = uFs
    f.upNextRows[i] = uRow
  end

  -- Live Waypoint Directional Arrow + Travel Arrival Auto-Progress Ticker (5 Hz only when visible)
  local elapsedAcc = 0
  local arrivalAcc = 0
  f:SetScript("OnUpdate", function(_, elapsed)
    local dt = elapsed or 0
    elapsedAcc = elapsedAcc + dt
    arrivalAcc = arrivalAcc + dt
    if elapsedAcc >= 0.20 then
      elapsedAcc = 0
      if activePrimaryLoc and f.locBtn:IsShown() then
        f.locFs:SetText(formatLiveDirection(activePrimaryLoc))
      end
    end
    if arrivalAcc >= 0.65 then
      arrivalAcc = 0
      if viewedCharKey == nil then
        pcall(checkActiveStepWorldAutoProgress, nil)
      end
    end
  end)

  hudFrame = f
  return f
end

refreshGuideHUD = function()
  local rec, isViewingPlayer, viewedKey, playerRec = getViewedCharacterRecord()
  if not rec or not playerRec then return end
  if not hudFrame then
    if not playerRec.guide.hud.shown then return end
    createGuideHUD()
  end
  local f = hudFrame

  -- Restore saved position from logged-in player's HUD prefs
  if not f.posInitialized then
    f.posInitialized = true
    f:ClearAllPoints()
    local h = playerRec.guide.hud
    if h.point and h.relPoint and type(h.x) == "number" and type(h.y) == "number" then
      f:SetPoint(h.point, UIParent, h.relPoint, h.x, h.y)
    else
      f:SetPoint("TOPLEFT", UIParent, "TOPLEFT", 22, -135)
    end
  end

  if not playerRec.guide.hud.shown then
    f:Hide()
    return
  end
  f:Show()

  if not hasGuideDataset() then
    f.progFs:SetText("Sync in LiteForge app")
    f.barFill:SetWidth(1)
    f.charBar:Hide(); f.cDrawer:Hide(); f.rDrawer:Hide(); f.bDrawer:Hide(); f.dDrawer:Hide()
    for i = 1, 2 do f.upNextRows[i]:Hide() end
    f.card:Show()
    f.card:ClearAllPoints()
    f.card:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, 0)
    f.card:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, 0)
    f.catPill:Hide(); f.secFs:SetText("")
    f.mainFs:SetPoint("TOPLEFT", 8, -10)
    f.mainFs:SetText("Open LiteForge on your desktop and click 'Install / Upgrade Companion' in the Guide tab to load the WoW Forever Leveling Guide data.")
    f.objFs:Hide(); f.locBtn:Hide(); f.trackBtn:Hide(); f.catchUpBtn:Hide(); f.actRow:Hide()
    local hText = math.max(54, (f.mainFs:GetStringHeight() or 40) + 22)
    f.card:SetHeight(hText)
    f.body:Show()
    f:SetHeight(38 + hText + 10)
    return
  end

  inferRouteSettingsIfNeeded(rec)
  local settings = rec.guide.settings
  local ready = isRouteReady(settings)
  local route = ready and getApplicableSteps(settings) or {}
  local progress = rec.guide.progress

  local doneCount, skipCount, deferredList, pendingList = 0, 0, {}, {}
  local stepNumById = {}
  for i = 1, #route do
    local st = route[i]
    stepNumById[st.id] = i
    local status = getStepStatus(progress, st)
    if status == "done" then
      doneCount = doneCount + 1
    elseif status == "skipped" then
      skipCount = skipCount + 1
    elseif status == "deferred" then
      deferredList[#deferredList + 1] = st
    else
      pendingList[#pendingList + 1] = st
    end
  end

  local total = #route
  local finished = doneCount + skipCount
  local pct = (total > 0) and math.floor((finished / total) * 100 + 0.5) or 0
  f.progFs:SetText(ready and string.format("%d/%d (%d%%)", finished, total, pct) or "Choose Route")
  local maxBarW = f:GetWidth() - 2
  f.barFill:SetWidth(math.max(1, math.floor(maxBarW * ((total > 0) and (finished / total) or 0))))
  f.laterBtn.label:SetText(string.format("Later (%d)", #deferredList))
  f.autoBtn.label:SetText((playerRec.guide.hud.autoSync ~= false) and "Auto: ON" or "Auto: OFF")

  if playerRec.guide.hud.collapsed then
    f.minBtn.label:SetText("+")
    f.body:Hide()
    f:SetHeight(33)
    return
  end
  f.minBtn.label:SetText("–")
  f.body:Show()

  -- Tracked Character Select Bar
  local trackedChars = getTrackedCharactersList()
  f.charBar:Show()
  local cHex = classHexFor(rec.class)
  local recLvlNum = tonumber(rec.level) or 0
  local lvlStr = (recLvlNum > 0) and ("Lv " .. tostring(recLvlNum) .. " ") or ""
  local activeCls = (ready and settings.class) or (rec.class ~= "UNKNOWN" and string.lower(tostring(rec.class or "")) or "")
  local activeSpecId = normalizeSpecForClass(activeCls, settings and settings.spec)
  local activeSpecPlan = (activeCls ~= "") and getSpecPlan(activeCls, activeSpecId) or nil
  local specShort = activeSpecPlan and activeSpecPlan.short or ""
  local routeTag = ready
    and (titleCaseWord(settings.race) .. " " .. (specShort ~= "" and (specShort .. " ") or "") .. titleCaseWord(settings.class))
    or titleCaseWord(rec.class ~= "UNKNOWN" and rec.class or "")
  local altTag = (not isViewingPlayer) and " |cFFD4A853(Alt)|r" or ""
  local activeLogCount = (type(rec.quests) == "table" and type(rec.quests.active) == "table") and #rec.quests.active or 0
  local logCap = isForeverClient() and 40 or ((getClientTocVersion() >= 20000) and 25 or 20)
  local logTag = (activeLogCount > 0) and string.format(" · %d/%d log", activeLogCount, logCap) or ""
  f.charBarFs:SetText(string.format("|c%s● %s|r%s |cFF94A3BC· %s%s%s|r", cHex, tostring(rec.name or "?"), altTag, lvlStr, routeTag, logTag))
  f.charSwitchBtn.label:SetText(string.format("Chars (%d) ▾", math.max(1, #trackedChars)))

  local function bindSpecButtons(b1, b2)
    if activeCls == "warrior" or activeCls == "paladin" then
      local s1 = (activeCls == "warrior") and "arms" or "ret"
      local l1 = (activeCls == "warrior") and "Arms (2H)" or "Ret (2H)"
      b1.label:SetText(l1)
      b2.label:SetText("Prot (Shield)")
      b1.setSelected(activeSpecId == s1)
      b2.setSelected(activeSpecId == "prot")
      local function setSp(newSp)
        if type(rec.guide.settings) ~= "table" then
          local rk = rec.raceKey or ((activeCls == "paladin") and "undead" or "orc")
          rec.guide.settings = { race = rk, class = activeCls, start = (rk == "tauren" and "tauren" or "durotar"), spec = newSp }
        else
          rec.guide.settings.spec = newSp
        end
        rec.guide.updatedAt = time()
        if isViewingPlayer then
          scanQuestsAndSyncGuide(false)
        else
          refreshGuideHUD()
        end
      end
      b1:SetScript("OnClick", function() setSp(s1) end)
      b2:SetScript("OnClick", function() setSp("prot") end)
      b1:Show(); b2:Show()
      return true
    else
      b1:Hide(); b2:Hide()
      return false
    end
  end

  local yCursor = -26

  -- Tracked Character Select Drawer
  if showCharDrawer then
    f.cDrawer:Show()
    f.cDrawer:ClearAllPoints()
    f.cDrawer:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
    f.cDrawer:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)
    local shownChars = math.min(6, #trackedChars)
    for i = 1, 6 do
      local cRow = f.charRows[i]
      if i <= shownChars then
        local item = trackedChars[i]
        local cr = item.rec
        local crHex = classHexFor(cr.class)
        local crLvl = (tonumber(cr.level) and tonumber(cr.level) > 0) and ("Lv " .. tostring(cr.level)) or ""
        local crCls = (cr.class and cr.class ~= "UNKNOWN") and titleCaseWord(cr.class) or ""
        local liveTag = item.isPlayer and " |cFF42C77A(Active)|r" or ""
        cRow.label:SetText(string.format("|c%s%s|r |cFF94A3BC%s %s|r%s", crHex, tostring(cr.name or item.key), crLvl, crCls, liveTag))
        cRow.setSelected(item.key == viewedKey)
        cRow:SetScript("OnClick", function()
          viewedCharKey = item.isPlayer and nil or item.key
          showCharDrawer = false
          refreshGuideHUD()
        end)
        cRow:Show()
      else
        cRow:Hide()
      end
    end
    local chHeight = math.max(32, shownChars * 22 + 10)
    f.cDrawer:SetHeight(chHeight)
    yCursor = yCursor - chHeight - 6
  else
    f.cDrawer:Hide()
  end

  -- Route Drawer
  if showRouteDrawer or not ready then
    f.rDrawer:Show()
    f.rDrawer:ClearAllPoints()
    f.rDrawer:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
    f.rDrawer:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)
    for rk, rb in pairs(f.raceButtons) do
      rb.setSelected(settings and settings.race == rk)
    end
    for sk, sb in pairs(f.startButtons) do
      sb.setSelected(settings and settings.start == sk)
    end
    local hasDualSpec = bindSpecButtons(f.rSpecBtn1, f.rSpecBtn2)
    f.rSpecLbl:SetShown(hasDualSpec)
    local rHeight = hasDualSpec and 100 or 76
    f.rDrawer:SetHeight(rHeight)
    yCursor = yCursor - rHeight - 6
  else
    f.rDrawer:Hide()
  end

  -- Build, Talent & Gold-Saver Skill Plan Drawer
  if showBuildDrawer and activeSpecPlan then
    f.bDrawer:Show()
    f.bDrawer:ClearAllPoints()
    f.bDrawer:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
    f.bDrawer:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)
    local bLines = {}
    bLines[#bLines + 1] = string.format("|cFFD4A853%s|r |cFF94A3BC(%s)|r", tostring(activeSpecPlan.name or ""), tostring(activeSpecPlan.role or ""))
    local checkLvl = (recLvlNum > 0) and recLvlNum or 10
    local tal = getSpecTalentForLevel(activeCls, activeSpecId, math.max(10, checkLvl))
    if tal then
      local tPrefix = (recLvlNum >= 10) and ("Lv " .. tostring(math.min(60, recLvlNum)) .. " Talent") or "Lv 10 First Talent"
      bLines[#bLines + 1] = string.format("|cFFA885F5%s:|r %s — |cFFFFFFFF%s (%s)|r", tPrefix, tostring(tal.tree or ""), tostring(tal.t or ""), tostring(tal.pts or ""))
    end
    local nextEven = math.min(60, math.max(2, (recLvlNum % 2 == 0 and recLvlNum > 0) and recLvlNum or (recLvlNum + 1)))
    local trInfo = getSpecTrainingForLevel(activeCls, activeSpecId, nextEven)
    if trInfo then
      if trInfo.p == "skip-visit" then
        bLines[#bLines + 1] = string.format("|cFFF59E0BLv %d Skills: ⊘ SKIP TRAINER VISIT (Save Mount Gold!)|r", nextEven)
      elseif type(trInfo.tr) == "table" and #trInfo.tr > 0 then
        bLines[#bLines + 1] = string.format("|cFF42C77ALv %d Train:|r %s", nextEven, table.concat(trInfo.tr, ", "))
      end
      if type(trInfo.sk) == "table" and #trInfo.sk > 0 then
        bLines[#bLines + 1] = string.format("|cFF94A3BCLv %d Skip:|r %s", nextEven, table.concat(trInfo.sk, ", "))
      end
    end
    f.bText:SetText(table.concat(bLines, "\n"))
    local bh = (f.bText:GetStringHeight() or 48) + 14
    local hasDual = bindSpecButtons(f.bSpecBtn1, f.bSpecBtn2)
    if hasDual then
      f.bSpecBtn1:ClearAllPoints()
      f.bSpecBtn1:SetPoint("TOPLEFT", f.bDrawer, "TOPLEFT", 8, -bh)
      f.bSpecBtn2:ClearAllPoints()
      f.bSpecBtn2:SetPoint("TOPLEFT", f.bDrawer, "TOPLEFT", 158, -bh)
      bh = bh + 25
    end
    f.bDrawer:SetHeight(bh)
    yCursor = yCursor - bh - 6
  else
    f.bDrawer:Hide()
  end

  -- Deferred Drawer
  if showDeferredDrawer and ready then
    f.dDrawer:Show()
    f.dDrawer:ClearAllPoints()
    f.dDrawer:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
    f.dDrawer:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)
    local shownDef = math.min(5, #deferredList)
    f.dEmpty:SetShown(shownDef == 0)
    for i = 1, 5 do
      local row = f.deferredRows[i]
      if i <= shownDef then
        local dst = deferredList[i]
        row:Show()
        row.text:SetText(string.format("#%d %s", stepNumById[dst.id] or 0, resolveStepText(dst, settings)))
        row.resBtn:SetScript("OnClick", function() setGuideStepManual(dst.id, nil) end)
        row.doneBtn:SetScript("OnClick", function() setGuideStepManual(dst.id, "done") end)
        row.skipBtn:SetScript("OnClick", function() setGuideStepManual(dst.id, "skipped") end)
      else
        row:Hide()
      end
    end
    local dh = math.max(38, shownDef * 21 + 12)
    f.dDrawer:SetHeight(dh)
    yCursor = yCursor - dh - 6
  else
    f.dDrawer:Hide()
  end

  if not ready then
    f.card:Hide()
    for i = 1, 2 do f.upNextRows[i]:Hide() end
    f:SetHeight(38 + math.abs(yCursor) + 8)
    return
  end

  local activeStep = pendingList[1]
  f.card:Show()
  f.card:ClearAllPoints()
  f.card:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
  f.card:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)

  if not activeStep then
    activePrimaryLoc = nil
    f.catPill:Hide()
    f.secFs:SetText("")
    f.mainFs:SetPoint("TOPLEFT", 8, -12)
    f.mainFs:SetText(#deferredList > 0
      and "|cFF42C77AAll main steps complete!|r Click 'Later' above to finish deferred steps."
      or "|cFF42C77ARoute 100% Complete!|r Congratulations on finishing the guide.")
    f.objFs:Hide(); f.locBtn:Hide(); f.trackBtn:Hide(); f.catchUpBtn:Hide(); f.actRow:Hide()
    local ch = (f.mainFs:GetStringHeight() or 28) + 26
    f.card:SetHeight(ch)
    for i = 1, 2 do f.upNextRows[i]:Hide() end
    f:SetHeight(38 + math.abs(yCursor) + ch + 10)
    return
  end

  local cStyle = CATEGORY_STYLES[activeStep.cat] or CATEGORY_STYLES["note"]
  f.catPill:Show()
  setSolidTex(f.catPill.bg, cStyle.r, cStyle.g, cStyle.b, 0.25)
  f.catPill.fs:SetText("|c" .. cStyle.hex .. cStyle.label .. "|r")
  f.card.setBorderColor(cStyle.r, cStyle.g, cStyle.b, 0.55)

  local pathTitle = activeStep.path and cachedPathTitleById and cachedPathTitleById[activeStep.path]
  local stepLvlTag = activeStep.lvl and ("Lv " .. tostring(activeStep.lvl) .. " · ") or ""
  local secLabel = string.format("#%d · %s%s", stepNumById[activeStep.id] or 0, stepLvlTag, pathTitle or activeStep.sec or "")
  f.secFs:SetText(secLabel)

  f.mainFs:SetPoint("TOPLEFT", 8, -30)
  local bodyText = resolveStepText(activeStep, settings)
  if activeStep.conds and #activeStep.conds > 0 then
    bodyText = "|cFFD4A853[" .. table.concat(activeStep.conds, " · ") .. "]|r " .. bodyText
  end
  f.mainFs:SetText(bodyText)

  local innerY = -30 - (f.mainFs:GetStringHeight() or 18) - 6

  -- Build Objectives + Live Quest Progress + Class/Spec Skill Plan lines
  local extraLines = {}
  if activeStep.cat == "train" and activeSpecPlan then
    local tl = parseTrainLevelRequirement(activeStep)
    local trInfo = tl and getSpecTrainingForLevel(activeCls, activeSpecId, tl) or nil
    if trInfo then
      if trInfo.p == "skip-visit" then
        extraLines[#extraLines + 1] = string.format("|cFFF59E0B⊘ %s Lv %d: SKIP TRAINER VISIT — save mount gold!|r", tostring(activeSpecPlan.short or "Spec"), tl)
      else
        local pBadge = (trInfo.p == "essential") and "|cFF42C77A★ MUST TRAIN" or "|cFF5CAEF5● TRAIN IF IN TOWN"
        extraLines[#extraLines + 1] = string.format("%s (%s Lv %d):|r %s", pBadge, tostring(activeSpecPlan.short or "Spec"), tl, table.concat(trInfo.tr or {}, ", "))
      end
      if type(trInfo.sk) == "table" and #trInfo.sk > 0 then
        extraLines[#extraLines + 1] = "|cFF94A3BC⊘ Skip (Save Gold): " .. table.concat(trInfo.sk, ", ") .. "|r"
      end
      if trInfo.tip and trInfo.tip ~= "" then
        extraLines[#extraLines + 1] = "|cFFD4A853Build Tip: " .. trInfo.tip .. "|r"
      end
    end
    if tl and tl >= 10 then
      local tal = getSpecTalentForLevel(activeCls, activeSpecId, tl)
      if tal then
        extraLines[#extraLines + 1] = string.format("|cFFA885F5Lv %d Talent:|r %s — %s (%s)", tl, tostring(tal.tree or ""), tostring(tal.t or ""), tostring(tal.pts or ""))
      end
    end
  end
  local shownLiveQids = {}
  if type(activeStep.objs) == "table" then
    for i = 1, #activeStep.objs do
      local o = activeStep.objs[i]
      if matchesAudience(o.aud, settings) then
        local prefix = string.upper(tostring(o.act or "OBJECTIVE"))
        if prefix == "PROGRESS" then
          extraLines[#extraLines + 1] = "|cFF94A3BCAlong the way (" .. tostring(o.q) .. "):|r"
        elseif prefix == "PARTIAL" then
          extraLines[#extraLines + 1] = "|cFFF59E0BPARTIAL — " .. tostring(o.q) .. ":|r"
        else
          extraLines[#extraLines + 1] = "|cFFD4A853" .. prefix .. " — " .. tostring(o.q) .. ":|r"
        end
        if isViewingPlayer and o.qid and liveActiveQuests[o.qid] and #liveActiveQuests[o.qid].lines > 0 then
          shownLiveQids[o.qid] = true
          local lns = liveActiveQuests[o.qid].lines
          for j = 1, #lns do
            local col = lns[j].done and "|cFF42C77A✓ " or "|cFFE2E8F0• "
            extraLines[#extraLines + 1] = "  " .. col .. lns[j].text .. "|r"
          end
        elseif type(o.reqs) == "table" then
          for j = 1, #o.reqs do
            extraLines[#extraLines + 1] = "  |cFFCBD5E1• " .. o.reqs[j] .. "|r"
          end
        end
      end
    end
  end

  if isViewingPlayer then
    local reqQids = getStepRequiredQuests(activeStep, settings)
    for i = 1, #reqQids do
      local qid = reqQids[i]
      if not shownLiveQids[qid] then
        local live = liveActiveQuests[qid]
        if live then
          if #live.lines > 0 then
            for j = 1, #live.lines do
              local col = live.lines[j].done and "|cFF42C77A✓ " or "|cFFE2E8F0• "
              extraLines[#extraLines + 1] = col .. live.lines[j].text .. "|r"
            end
          elseif live.complete then
            extraLines[#extraLines + 1] = "|cFF42C77A✓ Quest complete in log — ready to turn in|r"
          end
        elseif activeStep.cat == "turn-in" or activeStep.cat == "objectives" then
          extraLines[#extraLines + 1] = "|cFFF59E0B! Quest not currently in your quest log|r"
        end
      end
    end
  end

  if activeStep.details and #activeStep.details > 0 then
    for i = 1, #activeStep.details do
      extraLines[#extraLines + 1] = "|cFFCBD5E1• " .. activeStep.details[i] .. "|r"
    end
  end
  if activeStep.inc and activeStep.inc ~= "" then
    extraLines[#extraLines + 1] = "|cFF94A3BCAlong the way: " .. activeStep.inc .. "|r"
  end
  if activeStep.pnote and activeStep.pnote ~= "" then
    extraLines[#extraLines + 1] = "|cFFD4A853Tip: " .. activeStep.pnote .. "|r"
  end

  if #extraLines > 0 then
    f.objFs:ClearAllPoints()
    f.objFs:SetPoint("TOPLEFT", f.card, "TOPLEFT", 8, innerY)
    f.objFs:SetText(table.concat(extraLines, "\n"))
    f.objFs:Show()
    innerY = innerY - (f.objFs:GetStringHeight() or 14) - 6
  else
    f.objFs:Hide()
  end

  -- Primary Location & Live Arrow
  activePrimaryLoc = nil
  if type(activeStep.locs) == "table" then
    for i = 1, #activeStep.locs do
      local loc = activeStep.locs[i]
      if matchesAudience(loc.aud, settings) then
        activePrimaryLoc = loc
        if loc.ess or loc.x then break end
      end
    end
  end

  if activePrimaryLoc then
    f.locBtn:ClearAllPoints()
    f.locBtn:SetPoint("TOPLEFT", f.card, "TOPLEFT", 8, innerY)
    f.locFs:SetText(formatLiveDirection(activePrimaryLoc))
    f.locBtn:Show()
    innerY = innerY - 22
  else
    f.locBtn:Hide()
  end

  -- 1-Click Quest Tracker button
  if activeStep.track then
    f.trackBtn:ClearAllPoints()
    f.trackBtn:SetPoint("TOPLEFT", f.card, "TOPLEFT", 8, innerY)
    f.trackBtn:SetScript("OnClick", function()
      local cnt = applyStepQuestTracker(activeStep, settings)
      print(string.format("|cFFD4A853LiteForge Guide:|r Updated quest tracker (%d active quest%s watched).", cnt, cnt == 1 and "" or "s"))
      setGuideStepManual(activeStep.id, "done")
    end)
    f.trackBtn:Show()
    innerY = innerY - 24
  else
    f.trackBtn:Hide()
  end

  -- 1-Click Dynamic Level Catch-Up button when player outlevels current route (e.g. after dungeon runs)
  local catchUpCount, outleveledFrom = 0, nil
  if isViewingPlayer and recLvlNum >= 3 then
    catchUpCount, outleveledFrom = countLevelCatchUpCandidates(rec, recLvlNum)
  end
  if catchUpCount and catchUpCount > 0 then
    f.catchUpBtn:ClearAllPoints()
    f.catchUpBtn:SetPoint("TOPLEFT", f.card, "TOPLEFT", 8, innerY)
    f.catchUpBtn.label:SetText(string.format("⚡ Catch Up → Lv %d (Skip %d Lv %d+ steps)", recLvlNum, catchUpCount, outleveledFrom or 1))
    f.catchUpBtn:Show()
    innerY = innerY - 24
  else
    f.catchUpBtn:Hide()
  end

  -- Action Bar
  f.actRow:Show()
  f.undoBtn:SetAlpha((#rec.guide.history > 0) and 1.0 or 0.45)
  f.compBtn:SetScript("OnClick", function() setGuideStepManual(activeStep.id, "done") end)
  f.deferBtn:SetScript("OnClick", function() setGuideStepManual(activeStep.id, "deferred") end)
  f.skipBtn:SetScript("OnClick", function() setGuideStepManual(activeStep.id, "skipped") end)

  local cardHeight = math.abs(innerY) + 34
  f.card:SetHeight(cardHeight)
  yCursor = yCursor - cardHeight - 5

  -- Upcoming 2 Steps Preview
  for i = 1, 2 do
    local uRow = f.upNextRows[i]
    local nextStep = pendingList[i + 1]
    if nextStep then
      uRow:ClearAllPoints()
      uRow:SetPoint("TOPLEFT", f.body, "TOPLEFT", 0, yCursor)
      uRow:SetPoint("TOPRIGHT", f.body, "TOPRIGHT", 0, yCursor)
      local stStyle = CATEGORY_STYLES[nextStep.cat] or CATEGORY_STYLES["note"]
      uRow.fs:SetText(string.format(
        "|c%s%s|r |cFF94A3BC#%d|r %s",
        stStyle.hex,
        stStyle.label,
        stepNumById[nextStep.id] or 0,
        resolveStepText(nextStep, settings)
      ))
      uRow.checkBtn:SetScript("OnClick", function() setGuideStepManual(nextStep.id, "done") end)
      uRow:Show()
      yCursor = yCursor - 27
    else
      uRow:Hide()
    end
  end

  f.body:SetHeight(math.abs(yCursor))
  f:SetHeight(38 + math.abs(yCursor) + 6)
end

local function toggleGuideHUD()
  local rec = ensureCharacterRecord()
  if not rec then return end
  createGuideHUD()
  rec.guide.hud.shown = not rec.guide.hud.shown
  if rec.guide.hud.shown then
    scanQuestsAndSyncGuide(false)
  end
  refreshGuideHUD()
end

-- Minimap Button
local minimapBtn = nil
local function updateMinimapButtonPos()
  if not minimapBtn or not Minimap then return end
  local angle = (type(LiteForgeCompanionDB) == "table" and tonumber(LiteForgeCompanionDB.minimapAngle)) or 215
  local rad = math.rad(angle)
  local r = ((Minimap:GetWidth() or 140) / 2) + 6
  minimapBtn:ClearAllPoints()
  minimapBtn:SetPoint("CENTER", Minimap, "CENTER", math.cos(rad) * r, math.sin(rad) * r)
end

local function createMinimapButton()
  if minimapBtn or not Minimap then return end
  local b = CreateFrame("Button", "LiteForgeMinimapButton", Minimap)
  b:SetSize(26, 26)
  b:SetFrameStrata("MEDIUM")
  b:SetFrameLevel(8)
  b:RegisterForClicks("LeftButtonUp", "RightButtonUp")
  b:RegisterForDrag("LeftButton")

  local bg = b:CreateTexture(nil, "BACKGROUND")
  bg:SetAllPoints()
  setSolidTex(bg, 0.08, 0.09, 0.13, 0.95)

  local br = makeBorderedBox(b, 0.08, 0.09, 0.13, 0.95, 0.83, 0.66, 0.33, 0.85)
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
      updateMinimapButtonPos()
    end)
  end)
  b:SetScript("OnDragStop", function(self)
    self:SetScript("OnUpdate", nil)
  end)

  b:SetScript("OnClick", function(_, button)
    if button == "RightButton" then
      pcall(scanOpenTradeSkill)
      local n = scanQuestsAndSyncGuide(true)
      print(string.format("|cFFD4A853LiteForge Companion:|r Synced cooldowns & guide (%d step%s updated).", n, n == 1 and "" or "s"))
    else
      toggleGuideHUD()
    end
  end)

  b:SetScript("OnEnter", function(self)
    if not GameTooltip then return end
    GameTooltip:SetOwner(self, "ANCHOR_LEFT")
    GameTooltip:AddLine("|cFFD4A853LiteForge|r Companion")
    GameTooltip:AddLine("Left-Click: Toggle Leveling Guide HUD", 0.85, 0.88, 0.95)
    GameTooltip:AddLine("Right-Click: Sync Quests & Cooldowns", 0.85, 0.88, 0.95)
    GameTooltip:AddLine("Drag: Move around minimap", 0.60, 0.64, 0.72)
    GameTooltip:Show()
  end)
  b:SetScript("OnLeave", function()
    if GameTooltip then GameTooltip:Hide() end
  end)

  minimapBtn = b
  updateMinimapButtonPos()
end

-- ============================================================================
-- 5. Passive Global Codex Collector (Items, Spells, Quests, NPCs, Objects & Drops)
-- ============================================================================

local MAX_CODEX_ITEMS = 2000
local MAX_CODEX_NPCS = 1500
local MAX_CODEX_QUESTS = 800
local MAX_CODEX_OBJECTS = 600
local MAX_CODEX_SPELLS = 1000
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
  if InCombatLockdown and InCombatLockdown() then return end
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
        if InCombatLockdown and InCombatLockdown() then return end
        local _, link = tip:GetItem()
        if link then pcall(recordCodexItem, link) end
      end)
    end)
  end
  pcall(function()
    GameTooltip:HookScript("OnShow", function()
      if InCombatLockdown and InCombatLockdown() then return end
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

-- ============================================================================
-- 6. Event Dispatcher & Slash Commands
-- ============================================================================

local tradeSkillScanSeq = 0
local function scheduleTradeSkillScan()
  pcall(scanOpenTradeSkill)
  if C_Timer and C_Timer.After then
    tradeSkillScanSeq = tradeSkillScanSeq + 1
    local seq = tradeSkillScanSeq
    C_Timer.After(0.35, function()
      if seq == tradeSkillScanSeq then pcall(scanOpenTradeSkill) end
    end)
    C_Timer.After(1.2, function()
      if seq == tradeSkillScanSeq then pcall(scanOpenTradeSkill) end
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
  if isTradeSkillWindowOpen() then
    scanOpenTradeSkill()
  else
    scanKnownOnly()
  end
end

local cooldownUpdatePending = false
local function scheduleCooldownEventScan(delay)
  if InCombatLockdown and InCombatLockdown() then return end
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

local questScanPending = false
local function scheduleQuestGuideScan(delay)
  if C_Timer and C_Timer.After then
    if not questScanPending then
      questScanPending = true
      C_Timer.After(delay or 0.35, function()
        questScanPending = false
        pcall(scanQuestsAndSyncGuide, false)
      end)
    end
  else
    pcall(scanQuestsAndSyncGuide, false)
  end
end

local function initializeGuideOnLogin()
  local rec = ensureCharacterRecord()
  if not rec then return end
  createMinimapButton()

  -- Smart default HUD visibility on first character login:
  -- Auto-show on WoW Forever characters below level 60 whose race is in the Horde leveling guide.
  if rec.guide.hud.shown == nil then
    local lvl = tonumber(rec.level) or 0
    if hasGuideDataset() and isForeverClient() and rec.raceKey and RACE_CLASSES[rec.raceKey] and lvl > 0 and lvl < 60 then
      rec.guide.hud.shown = true
    else
      rec.guide.hud.shown = false
    end
  end

  scanQuestsAndSyncGuide(false)
  if rec.guide.hud.shown then
    createGuideHUD()
    refreshGuideHUD()
  end
end

local frame = CreateFrame("Frame")
for _, ev in ipairs({
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "PLAYER_LEVEL_UP",
  "ZONE_CHANGED_NEW_AREA",
  "ZONE_CHANGED",
  "ZONE_CHANGED_INDOORS",
  "HEARTHSTONE_BOUND",
  "TAXIMAP_OPENED",
  "TRAINER_SHOW",
  "TRAINER_CLOSED",
  "LEARNED_SPELL_IN_TAB",
  "MERCHANT_SHOW",
  "MERCHANT_CLOSED",
  "LOOT_READY",
  "LOOT_OPENED",
  "QUEST_DETAIL",
  "QUEST_COMPLETE",
  "PLAYER_TARGET_CHANGED",
  "UPDATE_MOUSEOVER_UNIT",
  "QUEST_ACCEPTED",
  "QUEST_TURNED_IN",
  "QUEST_REMOVED",
  "QUEST_LOG_UPDATE",
  "QUEST_WATCH_UPDATE",
  "QUEST_WATCH_LIST_CHANGED",
  "UNIT_QUEST_LOG_CHANGED",
  "TRADE_SKILL_SHOW",
  "TRADE_SKILL_UPDATE",
  "TRADE_SKILL_LIST_UPDATE",
  "CRAFT_SHOW",
  "CRAFT_UPDATE",
  "UNIT_SPELLCAST_SUCCEEDED",
  "SPELL_UPDATE_COOLDOWN",
  "BAG_UPDATE_COOLDOWN",
  "BAG_UPDATE_DELAYED",
}) do
  pcall(function()
    frame:RegisterEvent(ev)
  end)
end

frame:SetScript("OnEvent", function(_, event, arg1, arg2, arg3)
  if event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    pcall(scanKnownOnly)
    pcall(initializeGuideOnLogin)
    scheduleCodexPassiveSweep(3.5)
    if C_Timer and C_Timer.After then
      C_Timer.After(2.0, function()
        if not (InCombatLockdown and InCombatLockdown()) then
          pcall(scanKnownOnly)
        end
        pcall(scanQuestsAndSyncGuide, false)
      end)
    end
  elseif event == "BAG_UPDATE_DELAYED" then
    scheduleCodexPassiveSweep(4.0)
  elseif event == "QUEST_TURNED_IN" then
    if type(arg1) == "number" and arg1 > 0 then
      sessionTurnedInQuests[arg1] = true
      sessionAcceptedQuests[arg1] = nil
      local prevTitle = liveActiveQuests[arg1] and liveActiveQuests[arg1].title
      if not prevTitle and C_QuestLog and C_QuestLog.GetTitleForQuestID then
        local okT, t = pcall(C_QuestLog.GetTitleForQuestID, arg1)
        if okT and type(t) == "string" then prevTitle = t end
      end
      if type(prevTitle) == "string" and prevTitle ~= "" then
        local nt = normalizeQuestTitle(prevTitle)
        if nt ~= "" then sessionTurnedInTitles[nt] = true end
      end
    end
    pcall(scanQuestsAndSyncGuide, false)
    if C_Timer and C_Timer.After then
      C_Timer.After(0.30, function() pcall(scanQuestsAndSyncGuide, false) end)
      C_Timer.After(1.00, function() pcall(scanQuestsAndSyncGuide, false) end)
    end
  elseif event == "QUEST_ACCEPTED" then
    -- Classic passes (questLogIndex, questID); Retail passes (questID)
    local qid = (type(arg2) == "number" and arg2 > 0 and arg2)
      or (type(arg1) == "number" and arg1 > 0 and arg2 == nil and arg1)
      or nil
    if qid then
      sessionAcceptedQuests[qid] = true
    end
    pcall(scanQuestsAndSyncGuide, false)
    if C_Timer and C_Timer.After then
      C_Timer.After(0.25, function() pcall(scanQuestsAndSyncGuide, false) end)
      C_Timer.After(1.00, function() pcall(scanQuestsAndSyncGuide, false) end)
    end
  elseif event == "QUEST_REMOVED" then
    if type(arg1) == "number" and arg1 > 0 then
      sessionAcceptedQuests[arg1] = nil
    end
    scheduleQuestGuideScan(0.15)
  elseif event == "PLAYER_LEVEL_UP" then
    if type(arg1) == "number" and arg1 > 0 then
      local rec = ensureCharacterRecord()
      if rec then
        rec.level = math.max(tonumber(rec.level) or 0, arg1)
      end
    end
    pcall(scanQuestsAndSyncGuide, false)
    if C_Timer and C_Timer.After then
      C_Timer.After(0.50, function() pcall(scanQuestsAndSyncGuide, false) end)
    end
  elseif event == "QUEST_LOG_UPDATE" or event == "QUEST_WATCH_UPDATE" or event == "QUEST_WATCH_LIST_CHANGED" then
    scheduleQuestGuideScan(0.25)
  elseif event == "UNIT_QUEST_LOG_CHANGED" then
    if arg1 == "player" then
      scheduleQuestGuideScan(0.20)
    end
  elseif event == "ZONE_CHANGED_NEW_AREA" or event == "ZONE_CHANGED" or event == "ZONE_CHANGED_INDOORS" then
    local rec = ensureCharacterRecord()
    pcall(checkActiveStepWorldAutoProgress, event)
    if rec and hudFrame and hudFrame:IsShown() then
      pcall(refreshGuideHUD)
    end
  elseif event == "HEARTHSTONE_BOUND" or event == "TAXIMAP_OPENED" then
    ensureCharacterRecord()
    pcall(checkActiveStepWorldAutoProgress, event)
  elseif event == "TRAINER_SHOW" then
    trainerSessionOpened = true
  elseif event == "LEARNED_SPELL_IN_TAB" then
    if trainerSessionOpened then
      pcall(checkActiveStepWorldAutoProgress, event)
    end
  elseif event == "TRAINER_CLOSED" then
    if trainerSessionOpened then
      trainerSessionOpened = false
      pcall(checkActiveStepWorldAutoProgress, event)
    end
  elseif event == "MERCHANT_SHOW" then
    merchantSessionOpened = true
    pcall(scanCodexMerchant)
  elseif event == "MERCHANT_CLOSED" then
    if merchantSessionOpened then
      merchantSessionOpened = false
      pcall(checkActiveStepWorldAutoProgress, event)
    end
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
  elseif event == "UNIT_SPELLCAST_SUCCEEDED" then
    if arg1 ~= "player" then return end
    if type(arg3) == "number" and KNOWN_SPELLS_BY_ID[arg3] then
      sessionCastSpells[arg3] = true
    end
    if InCombatLockdown and InCombatLockdown() then return end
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
SLASH_LITEFORGECOMPANION4 = "/lfguide"
SlashCmdList["LITEFORGECOMPANION"] = function(msg)
  local cmd = string.lower(string.match(tostring(msg or ""), "^%s*(.-)%s*$") or "")
  if cmd == "guide" or cmd == "hud" or cmd == "toggle" then
    toggleGuideHUD()
    return
  elseif cmd == "sync" then
    local n = scanQuestsAndSyncGuide(true)
    print(string.format("|cFFD4A853LiteForge Guide:|r Synced quest history (%d step%s updated).", n, n == 1 and "" or "s"))
    return
  elseif cmd == "catchup" then
    triggerManualLevelCatchUp()
    return
  elseif cmd == "reset" or cmd == "resetpos" then
    local rec = ensureCharacterRecord()
    if rec then
      rec.guide.hud.point = nil
      rec.guide.hud.x = nil
      rec.guide.hud.y = nil
      rec.guide.hud.shown = true
      rec.guide.hud.collapsed = false
    end
    if hudFrame then
      hudFrame.posInitialized = false
    end
    createGuideHUD()
    refreshGuideHUD()
    print("|cFFD4A853LiteForge Guide:|r HUD position reset.")
    return
  end

  pcall(scanOpenTradeSkill)
  pcall(scanQuestsAndSyncGuide, false)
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
    print("|cFFD4A853LiteForge Companion:|r Tracked " .. tostring(count) .. " cooldown(s) for " .. playerName .. ": " .. table.concat(names, ", "))
  else
    print("|cFFD4A853LiteForge Companion:|r Loaded for " .. playerName .. " (0 long tradeskill cooldowns found — type |cFFD4A853/lc guide|r to toggle the Leveling Guide HUD or |cFFD4A853/lc sync|r to sync quest progress).")
  end
end
