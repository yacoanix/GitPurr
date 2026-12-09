//! `git init` with an optional README, `.gitignore` template and initial commit.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git::cli::{run_git, run_git_env};

pub const DEFAULT_BRANCH: &str = "main";

/// A built-in `.gitignore` template.
#[derive(Debug, Clone, Copy)]
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub content: &'static str,
}

pub const TEMPLATES: [Template; 6] = [
    Template {
        id: "generic",
        name: "Generic",
        content: "# OS files\n.DS_Store\nThumbs.db\n\n# Editors\n.vscode/\n.idea/\n*.swp\n\n# Logs and temporary files\n*.log\n*.tmp\n",
    },
    Template {
        id: "node",
        name: "Node",
        content: "node_modules/\ndist/\nbuild/\ncoverage/\n.env\n.env.local\n*.log\nnpm-debug.log*\n.DS_Store\n",
    },
    Template {
        id: "rust",
        name: "Rust",
        content: "/target\n**/*.rs.bk\n*.pdb\n.DS_Store\n",
    },
    Template {
        id: "python",
        name: "Python",
        content: "__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.env\n*.egg-info/\ndist/\nbuild/\n.pytest_cache/\n.DS_Store\n",
    },
    Template {
        id: "java",
        name: "Java",
        content: "*.class\n*.jar\n*.war\ntarget/\nbuild/\n.gradle/\nout/\n.idea/\n*.iml\n.DS_Store\n",
    },
    Template {
        id: "go",
        name: "Go",
        content: "*.exe\n*.test\n*.out\n/bin/\n/vendor/\ngo.work\n.DS_Store\n",
    },
];

/// Id and display name of every template, for the dialog.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
}

pub fn template_infos() -> Vec<TemplateInfo> {
    TEMPLATES
        .iter()
        .map(|t| TemplateInfo {
            id: t.id.to_string(),
            name: t.name.to_string(),
        })
        .collect()
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InitOptions {
    /// Folder to initialise; created when missing.
    pub dir: String,
    /// Name of the initial branch.
    pub branch: String,
    /// Id of a `.gitignore` template.
    pub gitignore: Option<String>,
    pub readme: bool,
    pub initial_commit: bool,
}

/// `init.defaultBranch` from the user's git configuration, or `main`.
pub fn default_branch() -> String {
    run_git(".", &["config", "--get", "init.defaultBranch"], None)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_BRANCH.to_string())
}

fn check_branch(branch: &str) -> AppResult<()> {
    let name = branch.trim();
    let invalid = name.is_empty()
        || name.starts_with('-')
        || run_git(".", &["check-ref-format", "--branch", name], None).is_err();
    if invalid {
        return Err(AppError::Other(format!("invalid branch name: {branch}")));
    }
    Ok(())
}

fn folder_title(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repository".to_string())
}

/// Initialises a repository and returns its working directory.
pub fn init_repository(opts: &InitOptions) -> AppResult<String> {
    init_with_env(opts, &[])
}

/// [`init_repository`] with extra environment for git (the commit identity in tests).
fn init_with_env(opts: &InitOptions, env: &[(&str, &str)]) -> AppResult<String> {
    let dir = Path::new(&opts.dir);
    if opts.dir.trim().is_empty() {
        return Err(AppError::Other("no folder given".into()));
    }
    check_branch(&opts.branch)?;
    let template = match &opts.gitignore {
        Some(id) => Some(
            TEMPLATES
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(|| AppError::Other(format!("unknown template: {id}")))?,
        ),
        None => None,
    };
    if dir.join(".git").exists() {
        return Err(AppError::Other(format!(
            "already a git repository: {}",
            opts.dir
        )));
    }
    std::fs::create_dir_all(dir)?;
    let repo = opts.dir.as_str();
    run_git(
        repo,
        &["init", &format!("--initial-branch={}", opts.branch.trim())],
        None,
    )?;

    // Existing files are never overwritten, and only the files created here are committed.
    let mut created: Vec<&str> = Vec::new();
    if let Some(t) = template {
        let file = dir.join(".gitignore");
        if !file.exists() {
            std::fs::write(&file, t.content)?;
            created.push(".gitignore");
        }
    }
    if opts.readme {
        let file = dir.join("README.md");
        if !file.exists() {
            std::fs::write(&file, format!("# {}\n", folder_title(dir)))?;
            created.push("README.md");
        }
    }
    if opts.initial_commit {
        let mut add = vec!["add", "--"];
        add.extend(created.iter().copied());
        if !created.is_empty() {
            run_git(repo, &add, None)?;
        }
        run_git_env(
            repo,
            &["commit", "--allow-empty", "-m", "Initial commit"],
            None,
            env,
        )?;
    }
    let canonical = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let text = canonical.to_string_lossy().into_owned();
    // Windows canonical paths carry a `\\?\` prefix the rest of the app never uses.
    Ok(text
        .strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Repository;

    fn options(dir: &Path) -> InitOptions {
        InitOptions {
            dir: dir.to_string_lossy().into_owned(),
            branch: "trunk".into(),
            gitignore: None,
            readme: false,
            initial_commit: false,
        }
    }

    #[test]
    fn templates_have_unique_ids_and_content() {
        let mut ids: Vec<_> = TEMPLATES.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TEMPLATES.len());
        assert!(TEMPLATES.iter().all(|t| !t.content.is_empty()));
        assert_eq!(template_infos().len(), 6);
    }

    #[test]
    fn initialises_with_the_chosen_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("new-repo");
        let path = init_repository(&options(&dir)).unwrap();
        let repo = Repository::open(&path).unwrap();
        assert!(repo.head().is_err(), "unborn branch");
        let head = std::fs::read_to_string(dir.join(".git").join("HEAD")).unwrap();
        assert_eq!(head.trim(), "ref: refs/heads/trunk");
    }

    const IDENTITY: [(&str, &str); 4] = [
        ("GIT_AUTHOR_NAME", "Tester"),
        ("GIT_AUTHOR_EMAIL", "t@example.com"),
        ("GIT_COMMITTER_NAME", "Tester"),
        ("GIT_COMMITTER_EMAIL", "t@example.com"),
    ];

    #[test]
    fn writes_templates_and_makes_the_initial_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let mut opts = options(tmp.path());
        opts.gitignore = Some("rust".into());
        opts.readme = true;
        opts.initial_commit = true;
        let path = init_with_env(&opts, &IDENTITY).unwrap();
        assert!(tmp.path().join(".gitignore").is_file());
        assert!(tmp.path().join("README.md").is_file());
        let repo = Repository::open(&path).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().unwrap(), Some("Initial commit"));
        assert_eq!(repo.head().unwrap().shorthand().unwrap(), "trunk");
        let tree = head.tree().unwrap();
        assert!(tree.get_name(".gitignore").is_some());
        assert!(tree.get_name("README.md").is_some());
    }

    #[test]
    fn initial_commit_can_be_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let mut opts = options(tmp.path());
        opts.initial_commit = true;
        let path = init_with_env(&opts, &IDENTITY).unwrap();
        let repo = Repository::open(&path).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.tree().unwrap().len(), 0);
    }

    #[test]
    fn existing_files_are_not_overwritten_or_committed() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("README.md"), "mine").unwrap();
        let mut opts = options(tmp.path());
        opts.readme = true;
        init_repository(&opts).unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("README.md")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn rejects_invalid_input() {
        let tmp = tempfile::tempdir().unwrap();
        let mut bad_branch = options(tmp.path());
        bad_branch.branch = "bad name".into();
        assert!(init_repository(&bad_branch).is_err());
        let mut bad_template = options(tmp.path());
        bad_template.gitignore = Some("cobol".into());
        assert!(init_repository(&bad_template).is_err());
        let mut empty = options(tmp.path());
        empty.dir = " ".into();
        assert!(init_repository(&empty).is_err());
    }

    #[test]
    fn refuses_an_existing_repository() {
        let tmp = tempfile::tempdir().unwrap();
        init_repository(&options(tmp.path())).unwrap();
        assert!(init_repository(&options(tmp.path())).is_err());
    }

    #[test]
    fn default_branch_is_never_empty() {
        assert!(!default_branch().is_empty());
    }
}
