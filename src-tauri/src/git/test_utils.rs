//! Fixture repositories for tests.

use git2::{Oid, Repository, Signature};
use tempfile::TempDir;

pub struct Fixture {
    pub dir: TempDir,
    pub repo: Repository,
}

impl Fixture {
    /// Creates an empty repository whose initial branch is `main`.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut opts = git2::RepositoryInitOptions::new();
        opts.initial_head("main");
        let repo = Repository::init_opts(dir.path(), &opts).unwrap();
        // Identity and a deterministic setup so CLI commits behave the same everywhere.
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Tester").unwrap();
        config.set_str("user.email", "tester@example.com").unwrap();
        config.set_bool("commit.gpgsign", false).unwrap();
        config.set_str("core.autocrlf", "false").unwrap();
        Fixture { dir, repo }
    }

    pub fn path_str(&self) -> &str {
        self.dir.path().to_str().unwrap()
    }

    pub fn sig() -> Signature<'static> {
        Signature::now("Tester", "tester@example.com").unwrap()
    }

    /// Writes `file`, stages it and commits on HEAD. Returns the new commit id.
    pub fn commit(&self, file: &str, content: &str, message: &str) -> Oid {
        self.commit_bytes(file, content.as_bytes(), message)
    }

    /// [`Fixture::commit`] with raw bytes (any text encoding).
    pub fn commit_bytes(&self, file: &str, content: &[u8], message: &str) -> Oid {
        std::fs::write(self.dir.path().join(file), content).unwrap();
        let mut index = self.repo.index().unwrap();
        index.add_path(std::path::Path::new(file)).unwrap();
        index.write().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Self::sig();
        let parents: Vec<git2::Commit> = match self.repo.head() {
            Ok(h) => vec![h.peel_to_commit().unwrap()],
            Err(_) => vec![],
        };
        let parent_refs: Vec<&git2::Commit> = parents.iter().collect();
        self.repo
            .commit(Some("HEAD"), &sig, &sig, message, &tree, &parent_refs)
            .unwrap()
    }

    pub fn branch(&self, name: &str, target: Oid) {
        let commit = self.repo.find_commit(target).unwrap();
        self.repo.branch(name, &commit, false).unwrap();
    }

    pub fn lightweight_tag(&self, name: &str, target: Oid) {
        let obj = self.repo.find_object(target, None).unwrap();
        self.repo.tag_lightweight(name, &obj, false).unwrap();
    }

    pub fn annotated_tag(&self, name: &str, target: Oid) {
        let obj = self.repo.find_object(target, None).unwrap();
        self.repo
            .tag(name, &obj, &Self::sig(), "annotated", false)
            .unwrap();
    }

    /// Creates a fake remote-tracking ref `refs/remotes/<remote>/<name>`.
    pub fn remote_ref(&self, remote: &str, name: &str, target: Oid) {
        self.repo
            .reference(
                &format!("refs/remotes/{remote}/{name}"),
                target,
                true,
                "test",
            )
            .unwrap();
    }

    /// Modifies a tracked file and stashes the change.
    pub fn stash(&mut self, file: &str, message: &str) -> Oid {
        std::fs::write(self.dir.path().join(file), format!("dirty {message}")).unwrap();
        self.repo.stash_save(&Self::sig(), message, None).unwrap()
    }
}

/// Creates an empty bare repository (`main` as HEAD) to act as a `file://` remote.
pub fn bare_remote() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    crate::git::cli::run_git(path, &["init", "--bare", "-b", "main"], None).unwrap();
    dir
}

impl Fixture {
    /// Registers `remote` (a bare repository) as `origin`.
    pub fn add_origin(&self, remote: &TempDir) {
        crate::git::cli::run_git(
            self.path_str(),
            &["remote", "add", "origin", remote.path().to_str().unwrap()],
            None,
        )
        .unwrap();
    }

    /// Clones `remote` into a fresh temporary directory with a test identity.
    pub fn clone_of(remote: &TempDir) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        crate::git::cli::run_git(path, &["clone", remote.path().to_str().unwrap(), "."], None)
            .unwrap();
        let repo = Repository::open(dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Tester").unwrap();
        config.set_str("user.email", "tester@example.com").unwrap();
        config.set_bool("commit.gpgsign", false).unwrap();
        config.set_str("core.autocrlf", "false").unwrap();
        Fixture { dir, repo }
    }
}
