-- LiteForge Companion Core: Shared hub, SavedVariables store, Minimap button & Child Addon Manager.
-- Like BigWigs, LiteForge Companion installs as a lightweight Core plus optional child addons
-- (LiteForgeCompanion_Cooldowns, LiteForgeCompanion_Guide, LiteForgeCompanion_Codex) that can be
-- enabled or disabled individually from this Core manager (/lc modules or right-click minimap) or WoW's AddOn list.

local Core = _G.LiteForgeCompanionCore or {}
_G.LiteForgeCompanionCore = Core

Core.VERSION = "0.42.1"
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
  local realm = (GetRealmName and GetRealmName()) or "Unknown"
  if realm == "" then
    realm = "Unknown"
  end
  return realm .. " - " .. name, name, realm
end

function Core.getPlayerMapCoords()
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
    if charKey == "Unknown - Unknown" or string.find(charKey, " %- Unknown$") ~= nil then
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
  rec.name = name
  rec.realm = realm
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
pcall(function() coreFrame:RegisterEvent("PLAYER_LOGIN") end)
pcall(function() coreFrame:RegisterEvent("PLAYER_ENTERING_WORLD") end)
coreFrame:SetScript("OnEvent", function()
  Core.ensureCharacterRecord()
  Core.createMinimapButton()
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
