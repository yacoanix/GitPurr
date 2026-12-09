//! Git operations: reads through `git2`, writes and network operations through the system git CLI.

pub mod cli;
pub mod commit;
pub mod diff;
pub mod graph;
pub mod history;
pub mod journal;
pub mod ops;
pub mod patch;
pub mod refs;
pub mod remote;
pub mod repo;
pub mod rewrite;
pub mod search;
pub mod staging;
pub mod stash;
pub mod status;

#[cfg(test)]
pub mod test_utils;
