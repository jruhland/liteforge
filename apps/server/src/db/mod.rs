//! Centralized database repository layer for LiteForge server.
//!
//! All data lives in a single Managed Postgres database accessed through
//! `deadpool-postgres` (`crate::pg`) with versioned `refinery` migrations
//! (`server/migrations/V*.sql`).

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
pub mod packs_repo;
pub mod public_raids_repo;
pub mod wtf_backups_repo;
