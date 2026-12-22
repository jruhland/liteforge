# LiteForge Companion

A zero-overhead, multi-flavor World of Warcraft companion addon published alongside [LiteForge](https://github.com/jruhland/liteforge).

## What It Does
- Automatically tracks **long tradeskill cooldowns (≥ 1 hour)** across **Retail (Midnight / TWW)**, **Classic (Mists of Pandaria / Cataclysm / TBC Anniversary / Era)**, and **WoW Forever**.
- Exports cooldown ready timestamps to `WTF/Account/<ACCOUNT>/SavedVariables/LiteForgeCompanion.lua`.
- Whenever data exists for a WoW client, LiteForge automatically reveals the **Trade Skills** tab in the sidebar with live countdowns across all your characters.

## Slash Command
- `/lfcd` or `/liteforge` — Forces an immediate rescan and prints how many cooldowns are tracked for the current character.
