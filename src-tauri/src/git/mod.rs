//! Git operations: reads through `git2`, writes and network operations through the system git CLI.

pub mod cleanup;
pub mod cli;
pub mod clone;
pub mod commit;
pub mod diff;
pub mod encoding;
pub mod gitignore;
pub mod graph;
pub mod history;
pub mod init;
pub mod journal;
pub mod locate;
pub mod ops;
pub mod patch;
pub mod pullrequest;
pub mod refs;
pub mod remote;
pub mod repo;
pub mod rewrite;
pub mod search;
pub mod staging;
pub mod stash;
pub mod status;
pub mod submodule;
pub mod tags;
pub mod worktree;

#[cfg(test)]
mod bench;
#[cfg(test)]
pub mod test_utils;
