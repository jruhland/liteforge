-- LiteForgeCompanion_Armory: Disableable child addon that passively captures
-- character Reputations, PvP rank/honor stats, and known profession recipes
-- for the LiteForge Armory & public Crafter Directory (zero background CPU).
local LFC = _G.LiteForgeCompanionCore
if not LFC then return end

local function isInCombat()
  if InCombatLockdown and InCombatLockdown() then return true end
  if UnitAffectingCombat and UnitAffectingCombat("player") then return true end
  return false
end

local function captureReputationsAndPvp()
  if not LFC.isModuleActive("armory") or isInCombat() then return end
  local rec = LFC.ensureCharacterRecord and LFC.ensureCharacterRecord()
  if not rec then return end
  if type(rec.armory) ~= "table" then rec.armory = {} end

  -- 1. Reputations: scan visible list AND sweep GetFactionDataByID / GetFactionInfoByID
  --    so collapsed faction headers NEVER hide discovered reputations.
  local reputations = {}
  local seenFactions = {}
  local function addRep(fName, standingId, barMin, barMax, barValue, factionId)
    if type(fName) ~= "string" or fName == "" then return end
    local key = string.lower(fName)
    if seenFactions[key] then return end
    seenFactions[key] = true
    reputations[#reputations + 1] = {
      name = fName,
      factionId = factionId and math.floor(tonumber(factionId) or 0) or nil,
      standingId = math.floor(tonumber(standingId) or 4),
      barMin = math.floor(tonumber(barMin) or 0),
      barMax = math.floor(tonumber(barMax) or 0),
      barValue = math.floor(tonumber(barValue) or 0),
    }
  end

  if C_Reputation and C_Reputation.GetNumFactions and C_Reputation.GetFactionDataByIndex then
    local okF, numFactions = pcall(C_Reputation.GetNumFactions)
    if okF and type(numFactions) == "number" and numFactions > 0 then
      for fi = 1, math.min(numFactions, 250) do
        local okFd, fd = pcall(C_Reputation.GetFactionDataByIndex, fi)
        if okFd and type(fd) == "table" and (not fd.isHeader or fd.isHeaderWithRep) and type(fd.name) == "string" and fd.name ~= "" then
          addRep(
            fd.name,
            fd.reaction,
            fd.currentReactionThreshold,
            fd.nextReactionThreshold,
            fd.currentStanding,
            fd.factionID
          )
        end
      end
    end
  end
  if GetNumFactions and GetFactionInfo then
    local okF, numFactions = pcall(GetNumFactions)
    if okF and type(numFactions) == "number" and numFactions > 0 then
      for fi = 1, math.min(numFactions, 250) do
        local okFi, fName, _, standingId, barMin, barMax, barValue, _, _, isHeader, _, hasRep, _, _, factionId = pcall(GetFactionInfo, fi)
        if okFi and (not isHeader or hasRep) and type(fName) == "string" and fName ~= "" then
          addRep(fName, standingId, barMin, barMax, barValue, factionId)
        end
      end
    end
  end
  -- Direct by-ID sweep catches every discovered faction even under collapsed headers (no UI mutation)
  if C_Reputation and C_Reputation.GetFactionDataByID then
    for fid = 1, 2600 do
      local okFd, fd = pcall(C_Reputation.GetFactionDataByID, fid)
      if okFd and type(fd) == "table" and (not fd.isHeader or fd.isHeaderWithRep) and type(fd.name) == "string" and fd.name ~= "" then
        local st = tonumber(fd.reaction) or 0
        local cur = tonumber(fd.currentStanding) or 0
        if st > 0 and (cur ~= 0 or (tonumber(fd.nextReactionThreshold) or 0) > 0) then
          addRep(
            fd.name,
            fd.reaction,
            fd.currentReactionThreshold,
            fd.nextReactionThreshold,
            fd.currentStanding,
            fd.factionID or fid
          )
        end
      end
    end
  elseif GetFactionInfoByID then
    for fid = 1, 2600 do
      local okFi, fName, _, standingId, barMin, barMax, barValue, _, _, isHeader, _, hasRep = pcall(GetFactionInfoByID, fid)
      if okFi and (not isHeader or hasRep) and type(fName) == "string" and fName ~= "" then
        local st = tonumber(standingId) or 0
        local cur = tonumber(barValue) or 0
        if st > 0 and (cur ~= 0 or (tonumber(barMax) or 0) > 0) then
          addRep(fName, standingId, barMin, barMax, barValue, fid)
        end
      end
    end
  end
  if #reputations > 0 then
    rec.armory.reputations = reputations
  end

  -- 2. PvP Rank & Honor Summary
  local pvp = {
    rank = 0,
    rankName = "",
    rankProgress = 0,
    lifetimeKills = 0,
    lifetimeHighestRank = 0,
    yesterdayKills = 0,
    yesterdayHonor = 0,
  }
  if UnitPVPRank then
    local okR, rawRank = pcall(UnitPVPRank, "player")
    if okR and type(rawRank) == "number" and rawRank > 0 then
      pvp.rank = math.max(0, math.floor(rawRank) - 4)
      if GetPVPRankInfo then
        local okRi, rName, rNum = pcall(GetPVPRankInfo, rawRank, "player")
        if okRi then
          if type(rName) == "string" then pvp.rankName = rName end
          if type(rNum) == "number" and rNum > 0 then pvp.rank = math.floor(rNum) end
        end
      end
    end
  end
  if GetPVPRankProgress then
    local okP, prog = pcall(GetPVPRankProgress)
    if okP and type(prog) == "number" then pvp.rankProgress = prog end
  end
  if GetPVPLifetimeStats then
    local okL, hks, _, highRank = pcall(GetPVPLifetimeStats)
    if okL then
      pvp.lifetimeKills = math.floor(tonumber(hks) or 0)
      pvp.lifetimeHighestRank = math.floor(tonumber(highRank) or 0)
    end
  end
  if GetPVPYesterdayStats then
    local okY, yHks, _, yHonor = pcall(GetPVPYesterdayStats)
    if okY then
      pvp.yesterdayKills = math.floor(tonumber(yHks) or 0)
      pvp.yesterdayHonor = math.floor(tonumber(yHonor) or 0)
    end
  end
  rec.armory.pvp = pvp
end

local function captureKnownTradeSkillRecipes()
  if not LFC.isModuleActive("armory") then return end
  if not GetTradeSkillLine or not GetNumTradeSkills or not GetTradeSkillInfo then return end
  local okL, profName, skillRank = pcall(GetTradeSkillLine)
  if not okL or type(profName) ~= "string" or profName == "" or profName == "UNKNOWN" then return end
  local rec = LFC.ensureCharacterRecord and LFC.ensureCharacterRecord()
  if not rec then return end
  if type(rec.armory) ~= "table" then rec.armory = {} end
  if type(rec.armory.recipes) ~= "table" then rec.armory.recipes = {} end

  local okN, numSkills = pcall(GetNumTradeSkills)
  local count = (okN and tonumber(numSkills)) or 0
  if count <= 0 then return end

  local items = {}
  local seen = {}
  for i = 1, math.min(count, 600) do
    local okI, rName, rType = pcall(GetTradeSkillInfo, i)
    if okI and rType ~= "header" and rType ~= "subheader" and type(rName) == "string" and rName ~= "" then
      local low = string.lower(rName)
      if not seen[low] then
        seen[low] = true
        local itemId = 0
        if GetTradeSkillItemLink then
          local okLk, link = pcall(GetTradeSkillItemLink, i)
          if okLk and type(link) == "string" then
            local idStr = string.match(link, "item:(%d+)")
            if idStr then itemId = tonumber(idStr) or 0 end
          end
        end
        items[#items + 1] = { name = rName, itemId = itemId }
      end
    end
  end

  if #items > 0 then
    rec.armory.recipes[profName] = {
      skill = math.floor(tonumber(skillRank) or 0),
      updatedAt = (time and time()) or 0,
      items = items,
    }
  end
end

local function captureKnownCraftRecipes()
  if not LFC.isModuleActive("armory") then return end
  if not GetCraftDisplaySkillLine or not GetNumCrafts or not GetCraftInfo then return end
  local okL, profName, skillRank = pcall(GetCraftDisplaySkillLine)
  if not okL or type(profName) ~= "string" or profName == "" then return end
  local rec = LFC.ensureCharacterRecord and LFC.ensureCharacterRecord()
  if not rec then return end
  if type(rec.armory) ~= "table" then rec.armory = {} end
  if type(rec.armory.recipes) ~= "table" then rec.armory.recipes = {} end

  local okN, numCrafts = pcall(GetNumCrafts)
  local count = (okN and tonumber(numCrafts)) or 0
  if count <= 0 then return end

  local items = {}
  local seen = {}
  for i = 1, math.min(count, 600) do
    local okI, rName, _, rType = pcall(GetCraftInfo, i)
    if okI and rType ~= "header" and type(rName) == "string" and rName ~= "" then
      local low = string.lower(rName)
      if not seen[low] then
        seen[low] = true
        items[#items + 1] = { name = rName, itemId = 0 }
      end
    end
  end

  if #items > 0 then
    rec.armory.recipes[profName] = {
      skill = math.floor(tonumber(skillRank) or 0),
      updatedAt = (time and time()) or 0,
      items = items,
    }
  end
end

if LFC.registerModule then
  LFC.registerModule("armory", {
    sweep = captureReputationsAndPvp,
    onEnable = function() pcall(captureReputationsAndPvp) end,
  })
end

local armoryFrame = CreateFrame("Frame")
for _, ev in ipairs({
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "UPDATE_FACTION",
  "PLAYER_PVP_KILLS_CHANGED",
  "PLAYER_PVP_RANK_CHANGED",
  "TRADE_SKILL_SHOW",
  "CRAFT_SHOW",
  "PLAYER_LOGOUT",
}) do
  pcall(function() armoryFrame:RegisterEvent(ev) end)
end

armoryFrame:SetScript("OnEvent", function(_, event)
  if not LFC.isModuleActive("armory") then return end
  if event == "TRADE_SKILL_SHOW" then
    pcall(captureKnownTradeSkillRecipes)
  elseif event == "CRAFT_SHOW" then
    pcall(captureKnownCraftRecipes)
  elseif event == "PLAYER_LOGIN" or event == "PLAYER_ENTERING_WORLD" then
    pcall(captureReputationsAndPvp)
    if C_Timer and C_Timer.After then
      C_Timer.After(4.5, function() pcall(captureReputationsAndPvp) end)
    end
  else
    pcall(captureReputationsAndPvp)
  end
end)
