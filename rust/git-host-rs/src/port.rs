#![forbid(unsafe_code)]

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use unicode_general_category::{GeneralCategory, get_general_category};

const REPO_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.');

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("Expected a Forgejo repository in owner/name form.")]
    Name,
    #[error("Forgejo returned an unexpected response.")]
    Response,
}

fn allowed(character: char) -> bool {
    use GeneralCategory::*;
    matches!(character, '_' | '-' | '.')
        || matches!(
            get_general_category(character),
            LowercaseLetter
                | UppercaseLetter
                | TitlecaseLetter
                | ModifierLetter
                | OtherLetter
                | DecimalNumber
                | LetterNumber
                | OtherNumber
        )
}

fn segment(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && name.chars().all(allowed)
}

pub fn repository_path(name: &str) -> Result<String, ProtocolError> {
    let (owner, repo) = name.split_once('/').ok_or(ProtocolError::Name)?;
    if !segment(owner) || !segment(repo) {
        return Err(ProtocolError::Name);
    }
    Ok(format!(
        "/repos/{}/{}",
        utf8_percent_encode(owner, REPO_SEGMENT),
        utf8_percent_encode(repo, REPO_SEGMENT),
    ))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Repository {
    pub id: i64,
    pub full_name: String,
    pub description: String,
    pub private: bool,
    pub default_branch: String,
    pub empty: bool,
}

pub fn repositories(payload: &[u8]) -> Result<Vec<Repository>, ProtocolError> {
    serde_json::from_slice::<Option<Vec<Repository>>>(payload)
        .map(Option::unwrap_or_default)
        .map_err(|_| ProtocolError::Response)
}

/// Python bridge for the original repository-name validator.
pub fn repo_path(name: String) -> Result<String, String> {
    repository_path(&name).map_err(|error| format!("ValueError: {error}"))
}

/// Python bridge for the original strict list-response decoder.
pub fn decode_repo_page(payload: String) -> Result<Vec<Value>, String> {
    let convert = |error| format!("lanolin.forgejo.ForgejoError: {error}");
    repositories(payload.as_bytes())
        .map_err(convert)?
        .into_iter()
        .map(|repo| serde_json::to_value(repo).map_err(|_| convert(ProtocolError::Response)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_encodes_names_without_allowing_extra_segments() {
        assert_eq!(
            repository_path("équipe/test-2").unwrap(),
            "/repos/%C3%A9quipe/test-2"
        );
        assert!(repository_path("team/..").is_err());
        assert!(repository_path("team/a/b").is_err());
        assert!(repository_path("team/a%2Fb").is_err());
    }

    #[test]
    fn paged_repo_results_accept_null_and_reject_mistyped_data() {
        assert!(repositories(b"null").unwrap().is_empty());
        assert!(repositories(br#"[{"id":"42"}]"#).is_err());
    }
}
