//! Git operations: reads through `git2`, writes and network operations through the system git CLI.

pub mod diff;
pub mod graph;
pub mod refs;
pub mod repo;
pub mod search;

#[cfg(test)]
pub mod test_utils;
