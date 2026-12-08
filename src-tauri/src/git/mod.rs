//! Git operations: reads through `git2`, writes and network operations through the system git CLI.

pub mod graph;
pub mod refs;
pub mod repo;

#[cfg(test)]
pub mod test_utils;
