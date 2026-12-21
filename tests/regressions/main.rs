//! Regressions for defects found by the 2026-12 review of the write path. Each
//! module holds the tests for one defect and says what the old code did.

mod active_fat;
mod directory_dotdot;
mod directory_into_itself;
mod directory_limit;
mod dot_names;
mod fixture;
mod free_marked_chain;
mod looping_directory;
mod power_loss_order;
mod rename_case;
mod rename_failure;
mod small_fat32;
mod zero_cluster_directory;
