-- LiteForgeCompanion_LootCouncil: Standalone, ultra-light, event-driven Loot Council
-- module for LiteForge Companion. Runs in memory during raid with live raid voting
-- over C_ChatInfo.SendAddonMessage (prefix LFLC1) and flushes awards to
-- LiteForgeCompanionDB.lootCouncil.awards for Desktop sync to Guild Loot History.
local LFC = _G.LiteForgeCompanionCore
if not LFC then return end

local PREFIX = "LFLC1"
local MAX_SAVED_AWARDS = 500
local MIN_AUTO_QUALITY = 3 -- Rare+

local RESPONSES = {
  { id = "BIS",   label = "BiS",   prio = 1, r = 0.29, g = 0.87, b = 0.50 },
  { id = "MAJOR", label = "Major", prio = 2, r = 0.38, g = 0.65, b = 0.98 },
  { id = "MINOR", label = "Minor", prio = 3, r = 0.18, g = 0.83, b = 0.75 },
  { id = "OS",    label = "OS",    prio = 4, r = 0.98, g = 0.75, b = 0.14 },
  { id = "PASS",  label = "Pass",  prio = 5, r = 0.61, g = 0.64, b = 0.69 },
}

local RESP_BY_ID = {}
for _, r in ipairs(RESPONSES) do
  RESP_BY_ID[r.id] = r
end

-- In-memory session state (fast, zero disk churn mid-pull)
local activeSession = nil -- { itemId, itemName, itemLink, icon, bossName, startedAt, votes = { [playerName] = { response, note, ts } } }
local pendingQueue = {}
local sessionFrame = nil
local voteFrame = nil
local candidateRows = {}

local function ensureLootStore()
  if type(LiteForgeCompanionDB) ~= "table" then
    LiteForgeCompanionDB = { schemaVersion = 3, characters = {} }
  end
  if type(LiteForgeCompanionDB.lootCouncil) ~= "table" then
    LiteForgeCompanionDB.lootCouncil = { awards = {} }
  end
  if type(LiteForgeCompanionDB.lootCouncil.awards) ~= "table" then
    LiteForgeCompanionDB.lootCouncil.awards = {}
  end
  return LiteForgeCompanionDB.lootCouncil
end

local function parseItemId(link)
  if type(link) ~= "string" then return 0 end
  local id = string.match(link, "item:(%d+)")
  return tonumber(id) or 0
end

local function getChatChannel()
  if IsInRaid and IsInRaid() then return "RAID" end
  if IsInGroup and IsInGroup() then return "PARTY" end
  return nil
end

local function canManageLoot()
  if not IsInGroup or not IsInGroup() then return true end -- solo testing
  if UnitIsGroupLeader and UnitIsGroupLeader("player") then return true end
  if UnitIsGroupAssistant and UnitIsGroupAssistant("player") then return true end
  return false
end

local function sendAddonMsg(payload)
  local ch = getChatChannel()
  if not ch then return end
  if C_ChatInfo and C_ChatInfo.SendAddonMessage then
    pcall(C_ChatInfo.SendAddonMessage, PREFIX, payload, ch)
  elseif SendAddonMessage then
    pcall(SendAddonMessage, PREFIX, payload, ch)
  end
end

local function recordAward(itemId, itemName, bossName, awardedTo, responseId, note)
  local store = ensureLootStore()
  local list = store.awards
  list[#list + 1] = {
    itemId = tonumber(itemId) or 0,
    itemName = tostring(itemName or ""),
    bossName = tostring(bossName or ""),
    awardedTo = tostring(awardedTo or ""),
    response = tostring(responseId or ""),
    note = tostring(note or ""),
    awardedBy = (UnitName and UnitName("player")) or "Unknown",
    realm = (GetRealmName and GetRealmName()) or "",
    ts = (time and time()) or 0,
  }
  while #list > MAX_SAVED_AWARDS do
    table.remove(list, 1)
  end
end

local function applyDarkGoldFrame(f)
  if not f or not f.SetBackdrop then return end
  f:SetBackdrop({
    bgFile = "Interface\\Buttons\\WHITE8X8",
    edgeFile = "Interface\\Buttons\\WHITE8X8",
    edgeSize = 1,
    insets = { left = 1, right = 1, top = 1, bottom = 1 },
  })
  f:SetBackdropColor(0.045, 0.055, 0.085, 0.96)
  f:SetBackdropBorderColor(0.83, 0.66, 0.33, 0.65)
end

local function refreshSessionUI()
  if not sessionFrame or not sessionFrame:IsShown() then return end
  if not activeSession then
    sessionFrame.title:SetText("LiteForge Loot Council")
    sessionFrame.sub:SetText("No active item — /lflc add <item> or open boss loot")
    sessionFrame.icon:SetTexture("Interface\\Icons\\INV_Misc_Coin_02")
    for _, row in ipairs(candidateRows) do row:Hide() end
    return
  end

  sessionFrame.title:SetText(activeSession.itemName or "Unknown Item")
  sessionFrame.sub:SetText(
    (activeSession.bossName ~= "" and activeSession.bossName .. " · " or "") ..
    "Click Award to record winner"
  )
  sessionFrame.icon:SetTexture(activeSession.icon or "Interface\\Icons\\INV_Misc_QuestionMark")

  -- Sort candidates by response priority, then alphabetically
  local sorted = {}
  for name, v in pairs(activeSession.votes) do
    local meta = RESP_BY_ID[v.response] or RESP_BY_ID.PASS
    sorted[#sorted + 1] = {
      name = name,
      response = meta,
      note = v.note or "",
    }
  end
  table.sort(sorted, function(a, b)
    if a.response.prio ~= b.response.prio then
      return a.response.prio < b.response.prio
    end
    return a.name < b.name
  end)

  local isLeader = canManageLoot()
  for i = 1, #candidateRows do
    local row = candidateRows[i]
    local entry = sorted[i]
    if entry then
      row.nameText:SetText(entry.name)
      row.respText:SetText(entry.response.label)
      row.respText:SetTextColor(entry.response.r, entry.response.g, entry.response.b)
      row.noteText:SetText(entry.note)
      if isLeader then
        row.awardBtn:Show()
        row.awardBtn:SetScript("OnClick", function()
          local s = activeSession
          if not s then return end
          recordAward(s.itemId, s.itemName, s.bossName, entry.name, entry.response.id, entry.note)
          sendAddonMsg(string.format("A|%d|%s|%s|%s", s.itemId, s.itemName, entry.name, entry.response.id))
          print(string.format("|cFFD4A853LiteForge LC:|r Awarded %s to |cFFFFFFFF%s|r (%s).", s.itemLink or s.itemName, entry.name, entry.response.label))
          activeSession = table.remove(pendingQueue, 1)
          refreshSessionUI()
        end)
      else
        row.awardBtn:Hide()
      end
      row:Show()
    else
      row:Hide()
    end
  end
end

local function ensureUI()
  if sessionFrame then return end

  sessionFrame = CreateFrame("Frame", "LiteForgeLootCouncilFrame", UIParent, "BackdropTemplate")
  sessionFrame:SetSize(430, 320)
  sessionFrame:SetPoint("CENTER", UIParent, "CENTER", 0, 40)
  sessionFrame:SetMovable(true)
  sessionFrame:EnableMouse(true)
  sessionFrame:RegisterForDrag("LeftButton")
  sessionFrame:SetScript("OnDragStart", sessionFrame.StartMoving)
  sessionFrame:SetScript("OnDragStop", sessionFrame.StopMovingOrSizing)
  sessionFrame:SetFrameStrata("DIALOG")
  applyDarkGoldFrame(sessionFrame)

  local closeBtn = CreateFrame("Button", nil, sessionFrame, "UIPanelCloseButton")
  closeBtn:SetPoint("TOPRIGHT", -2, -2)

  local icon = sessionFrame:CreateTexture(nil, "ARTWORK")
  icon:SetSize(34, 34)
  icon:SetPoint("TOPLEFT", 12, -12)
  sessionFrame.icon = icon

  local title = sessionFrame:CreateFontString(nil, "OVERLAY", "GameFontNormalLarge")
  title:SetPoint("TOPLEFT", icon, "TOPRIGHT", 10, 0)
  title:SetPoint("RIGHT", sessionFrame, "RIGHT", -34, 0)
  title:SetJustifyH("LEFT")
  title:SetTextColor(0.96, 0.77, 0.26)
  sessionFrame.title = title

  local sub = sessionFrame:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
  sub:SetPoint("TOPLEFT", title, "BOTTOMLEFT", 0, -2)
  sub:SetPoint("RIGHT", sessionFrame, "RIGHT", -34, 0)
  sub:SetJustifyH("LEFT")
  sub:SetTextColor(0.65, 0.68, 0.74)
  sessionFrame.sub = sub

  -- Candidate rows (reused pool, zero GC churn)
  for i = 1, 8 do
    local row = CreateFrame("Frame", nil, sessionFrame, "BackdropTemplate")
    row:SetSize(406, 26)
    row:SetPoint("TOPLEFT", 12, -56 - (i - 1) * 28)
    row:SetBackdrop({ bgFile = "Interface\\Buttons\\WHITE8X8" })
    row:SetBackdropColor(1, 1, 1, (i % 2 == 0) and 0.04 or 0.02)

    local nameText = row:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    nameText:SetPoint("LEFT", 8, 0)
    nameText:SetWidth(120)
    nameText:SetJustifyH("LEFT")
    row.nameText = nameText

    local respText = row:CreateFontString(nil, "OVERLAY", "GameFontNormalSmall")
    respText:SetPoint("LEFT", 132, 0)
    respText:SetWidth(60)
    respText:SetJustifyH("LEFT")
    row.respText = respText

    local noteText = row:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    noteText:SetPoint("LEFT", 196, 0)
    noteText:SetWidth(138)
    noteText:SetJustifyH("LEFT")
    noteText:SetTextColor(0.7, 0.73, 0.78)
    row.noteText = noteText

    local awardBtn = CreateFrame("Button", nil, row, "UIPanelButtonTemplate")
    awardBtn:SetSize(62, 20)
    awardBtn:SetPoint("RIGHT", -4, 0)
    awardBtn:SetText("Award")
    row.awardBtn = awardBtn

    row:Hide()
    candidateRows[i] = row
  end

  -- Compact Vote Response Bar at bottom
  local bar = CreateFrame("Frame", nil, sessionFrame)
  bar:SetSize(406, 26)
  bar:SetPoint("BOTTOMLEFT", 12, 10)
  for idx, r in ipairs(RESPONSES) do
    local b = CreateFrame("Button", nil, bar, "UIPanelButtonTemplate")
    b:SetSize(76, 24)
    b:SetPoint("LEFT", (idx - 1) * 82, 0)
    b:SetText(r.label)
    b:SetScript("OnClick", function()
      if not activeSession then return end
      local me = (UnitName and UnitName("player")) or "Unknown"
      activeSession.votes[me] = { response = r.id, note = "", ts = (time and time()) or 0 }
      sendAddonMsg(string.format("V|%d|%s|%s|", activeSession.itemId, me, r.id))
      refreshSessionUI()
    end)
  end

  voteFrame = bar
  sessionFrame:Hide()
end

local function startSessionForLink(link, bossName)
  if not LFC.isModuleActive("lootcouncil") then return end
  local itemId = parseItemId(link)
  if itemId <= 0 then return end
  local name, _, quality, _, _, _, _, _, _, icon = GetItemInfo(link)
  local session = {
    itemId = itemId,
    itemName = name or ("Item #" .. tostring(itemId)),
    itemLink = link,
    icon = icon,
    quality = tonumber(quality) or 3,
    bossName = tostring(bossName or ""),
    startedAt = (time and time()) or 0,
    votes = {},
  }
  if activeSession then
    pendingQueue[#pendingQueue + 1] = session
  else
    activeSession = session
  end
  ensureUI()
  sessionFrame:Show()
  refreshSessionUI()
  if canManageLoot() then
    sendAddonMsg(string.format("S|%d|%s|%s", itemId, session.itemName, session.bossName))
  end
end

local function handleLootOpened()
  if not LFC.isModuleActive("lootcouncil") or not GetNumLootItems then return end
  if not canManageLoot() then return end
  local bossName = (UnitExists and UnitExists("target") and UnitName("target")) or ""
  local n = tonumber(GetNumLootItems()) or 0
  for i = 1, n do
    local link = GetLootSlotLink and GetLootSlotLink(i)
    if link then
      local _, _, quality = GetItemInfo(link)
      if (tonumber(quality) or 0) >= MIN_AUTO_QUALITY then
        startSessionForLink(link, bossName)
      end
    end
  end
end

local function handleAddonMessage(prefix, message, _, sender)
  if prefix ~= PREFIX or not LFC.isModuleActive("lootcouncil") then return end
  if type(message) ~= "string" then return end
  local shortSender = string.match(tostring(sender or ""), "^([^%-]+)") or tostring(sender or "Unknown")
  local kind, a1, a2, a3, a4 = string.match(message, "^([^|]+)|([^|]*)|([^|]*)|([^|]*)|?(.*)$")
  if kind == "S" then
    local itemId = tonumber(a1) or 0
    if itemId > 0 then
      local _, _, _, _, _, _, _, _, _, icon = GetItemInfo(itemId)
      activeSession = {
        itemId = itemId,
        itemName = a2 ~= "" and a2 or ("Item #" .. tostring(itemId)),
        itemLink = nil,
        icon = icon,
        bossName = a3 or "",
        startedAt = (time and time()) or 0,
        votes = {},
      }
      ensureUI()
      sessionFrame:Show()
      refreshSessionUI()
    end
  elseif kind == "V" and activeSession then
    local itemId = tonumber(a1) or 0
    if itemId == activeSession.itemId then
      local who = (a2 ~= "" and a2) or shortSender
      activeSession.votes[who] = { response = a3 or "PASS", note = a4 or "", ts = (time and time()) or 0 }
      refreshSessionUI()
    end
  elseif kind == "A" then
    local itemId = tonumber(a1) or 0
    if activeSession and itemId == activeSession.itemId then
      activeSession = table.remove(pendingQueue, 1)
      refreshSessionUI()
    end
  end
end

if LFC.registerModule then
  LFC.registerModule("lootcouncil", {
    onEnable = function() ensureUI() end,
  })
end

if C_ChatInfo and C_ChatInfo.RegisterAddonMessagePrefix then
  pcall(C_ChatInfo.RegisterAddonMessagePrefix, PREFIX)
end

local evFrame = CreateFrame("Frame")
for _, ev in ipairs({ "LOOT_OPENED", "CHAT_MSG_ADDON" }) do
  pcall(function() evFrame:RegisterEvent(ev) end)
end
evFrame:SetScript("OnEvent", function(_, event, a1, a2, a3, a4)
  if event == "LOOT_OPENED" then
    pcall(handleLootOpened)
  elseif event == "CHAT_MSG_ADDON" then
    pcall(handleAddonMessage, a1, a2, a3, a4)
  end
end)

SLASH_LITEFORGELC1 = "/lflc"
SlashCmdList["LITEFORGELC"] = function(msg)
  local raw = string.match(tostring(msg or ""), "^%s*(.-)%s*$") or ""
  local cmd, rest = string.match(raw, "^(%S+)%s*(.*)$")
  cmd = string.lower(cmd or "")

  if cmd == "add" and rest ~= "" then
    startSessionForLink(rest, (UnitExists and UnitExists("target") and UnitName("target")) or "")
    return
  elseif cmd == "history" then
    local store = ensureLootStore()
    print(string.format("|cFFD4A853LiteForge LC:|r %d saved award(s) ready for Desktop sync.", #store.awards))
    return
  end

  ensureUI()
  if sessionFrame:IsShown() then
    sessionFrame:Hide()
  else
    sessionFrame:Show()
    refreshSessionUI()
  end
end
