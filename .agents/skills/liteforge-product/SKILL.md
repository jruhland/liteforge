---
name: liteforge-product
description: How to read, interpret, and update LiteForge's product guide (`product/README.md`), competitive matrix (`product/competitors/`), decision matrix (`product/decisions.md`), shipped log (`product/shipped.md`), and rejected/backlog ideas (`product/ideas.md`). Always use before pitching features, prioritizing work, running competitive analysis, or making product/architecture decisions.
---

# LiteForge Product Strategy & Decision Skill

## 1. Source-of-Truth Documents (Read Before Pitching or Designing)

Always consult the files under `product/` before proposing new features or making trade-off calls:

| File | Purpose |
|---|---|
| `product/README.md` | Product northstar, audience, and index of all product docs & competitor teardowns. |
| `product/decisions.md` | **Decision matrix** — durable architectural and product choices (and why). Do not silently reverse a recorded decision without asking the user. |
| `product/ideas.md` | **Rejected & Needs-Refinement log** — never re-propose anything listed under `Rejected / Thrown Away`. |
| `product/shipped.md` | Catalog of features already built so you build *on top of* existing capabilities instead of duplicating them. |
| `product/competitors/*.md` | **Competitive matrix** (e.g., `raiderio.md`) — feature-by-feature teardowns comparing LiteForge parity and differentiation opportunities. |

## 2. How to Interpret & Apply Each Matrix

- **Northstar Filter:** Every feature or polish proposal must clearly increase **player value** (for individual players, guilds, or raid leaders). Skip vanity metrics, busywork, or features better handled in-game than on the web.
- **Rejected Ideas Guardrail:** Before pitching ideas, check `product/ideas.md`. If an idea is rejected (e.g. Wipe Breakdown Card, web AH profit/alert dashboards, Bounty Board, combat sims), **do not re-pitch it or disguise a variant of it**.
- **Competitive Matrix Workflow:**
  1. When auditing a competitor, document concrete capabilities, gaps, and *where LiteForge can be strictly better* in `product/competitors/<name>.md` and link it from `product/README.md`.
  2. When implementing features inspired by a competitor, **name modules, routes, and database tables after the LiteForge product domain** (e.g., `guild_progress.rs`, `/api/v1/companion/tooltip-snapshot`) — never after the competitor or checklist labels like `parity`.
- **Backend-Driven Architecture:** Game rules, flavor-specific content, item/quest data, and raid metadata must stay backend-driven (scoped by flavor), never hardcoded in frontend components.
- **Privacy Guardrail:** Never expose user BattleTags (`Name#1234`) publicly on uploads, comments, LFG cards, guild rosters, or stats endpoints.

## 3. Keeping `product/` & Skills Current

- When the user approves or rejects a feature concept, update `product/ideas.md` right away with the decision and reason.
- When a major architectural or product choice is made, record it in `product/decisions.md`.
- When a significant feature ships, add it to `product/shipped.md`.
- When a competitor is added or re-evaluated, update `product/competitors/<name>.md` and `product/README.md`.
