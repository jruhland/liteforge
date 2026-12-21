//! Centralized database layer for `liteforge-market-server`.
//!
//! Architecture decision (lowest maintenance cost on single-machine SQLite):
//! - Uses `rusqlite` (bundled) directly inside typed repository modules rather than
//!   a heavy macro ORM (`diesel`) or async multi-DB ORM (`sea-orm`), preserving full
//!   access to SQLite FTS5, WAL tuning, `ON CONFLICT`, and fast CI builds.
//! - All schema evolution runs through `migrations::run_migrations` backed by
//!   `schema_migrations` inside transactions (no more silent `let _ = ALTER TABLE`).
//! - Handlers call repository functions (`groups_repo`, `loot_repo`, ...) instead of
//!   embedding raw SQL.

pub mod addon_mirror_repo;
pub mod armory_repo;
pub mod assignments_repo;
pub mod character_hub_repo;
pub mod codex_repo;
pub mod discord_repo;
pub mod game_config_repo;
pub mod groups_repo;
pub mod guides_repo;
pub mod guild_ops_repo;
pub mod guild_raids_repo;
pub mod logs_repo;
pub mod loot_repo;
pub mod market_repo;
pub mod migrations;
pub mod news_repo;
pub mod packs_repo;
pub mod public_raids_repo;
pub mod wtf_backups_repo;
