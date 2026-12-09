//! Tag details (tagger and message of annotated tags).

use git2::Repository;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::git::graph::lossy;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagDetails {
    pub name: String,
    /// `false` for lightweight tags, which carry no tagger or message of their own.
    pub annotated: bool,
    /// Commit the tag finally points at.
    pub target_sha: String,
    pub tagger_name: Option<String>,
    pub tagger_email: Option<String>,
    /// Unix seconds.
    pub tagger_time: Option<i64>,
    pub message: String,
}

/// Reads the details of tag `name`.
pub fn get_tag_details(path: &str, name: &str) -> AppResult<TagDetails> {
    let repo = Repository::open(path)?;
    let reference = repo
        .find_reference(&format!("refs/tags/{name}"))
        .map_err(|_| AppError::Other(format!("tag not found: {name}")))?;
    let target_sha = reference.peel_to_commit()?.id().to_string();
    let annotated = reference
        .target()
        .and_then(|oid| repo.find_tag(oid).ok())
        .map(|tag| {
            let tagger = tag.tagger();
            TagDetails {
                name: name.to_string(),
                annotated: true,
                target_sha: target_sha.clone(),
                tagger_name: tagger
                    .as_ref()
                    .map(|s| lossy(s.name_bytes()))
                    .filter(|n| !n.is_empty()),
                tagger_email: tagger
                    .as_ref()
                    .map(|s| lossy(s.email_bytes()))
                    .filter(|n| !n.is_empty()),
                tagger_time: tagger.as_ref().map(|s| s.when().seconds()),
                message: lossy(tag.message_bytes().unwrap_or_default())
                    .trim()
                    .to_string(),
            }
        });
    Ok(annotated.unwrap_or(TagDetails {
        name: name.to_string(),
        annotated: false,
        target_sha,
        tagger_name: None,
        tagger_email: None,
        tagger_time: None,
        message: String::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::ops::create_tag;
    use crate::git::test_utils::Fixture;

    #[test]
    fn annotated_tag_exposes_tagger_and_message() {
        let fx = Fixture::new();
        let sha = fx.commit("a.txt", "1\n", "one").to_string();
        create_tag(fx.path_str(), "v1", &sha, Some("release one\n\nnotes")).unwrap();
        let d = get_tag_details(fx.path_str(), "v1").unwrap();
        assert!(d.annotated);
        assert_eq!(d.target_sha, sha);
        assert_eq!(d.tagger_name.as_deref(), Some("Tester"));
        assert_eq!(d.tagger_email.as_deref(), Some("tester@example.com"));
        assert!(d.tagger_time.is_some());
        assert_eq!(d.message, "release one\n\nnotes");
    }

    #[test]
    fn lightweight_tag_has_no_tagger() {
        let fx = Fixture::new();
        let sha = fx.commit("a.txt", "1\n", "one").to_string();
        create_tag(fx.path_str(), "light", &sha, None).unwrap();
        let d = get_tag_details(fx.path_str(), "light").unwrap();
        assert!(!d.annotated);
        assert_eq!(d.target_sha, sha);
        assert_eq!(d.tagger_name, None);
        assert_eq!(d.message, "");
    }

    #[test]
    fn unknown_tag_is_an_error() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1\n", "one");
        assert!(get_tag_details(fx.path_str(), "nope").is_err());
    }
}
