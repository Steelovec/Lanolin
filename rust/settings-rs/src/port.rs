#![forbid(unsafe_code)]

use serde_json::{Value, json};
use thiserror::Error;
use unicode_general_category::{GeneralCategory, get_general_category};
use url::Url;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("LANOLIN_PROVIDER must be ollama or api.")]
    Provider,
    #[error("{0}")]
    Url(&'static str),
    #[error("LANOLIN_BASE_URL must use HTTPS for the hosted API.")]
    Https,
    #[error("LANOLIN_MODEL must name a model with printable characters.")]
    Model,
    #[error("LANOLIN_API_KEY is required for the hosted API.")]
    MissingKey,
    #[error("LANOLIN_API_KEY must be empty for Ollama.")]
    UnexpectedKey,
    #[error("LANOLIN_API_KEY must contain only printable ASCII without spaces.")]
    InvalidKey,
    #[error("LANOLIN_TIMEOUT_SECONDS must be a positive finite number.")]
    Timeout,
    #[error("LANOLIN_MAX_INPUT_CHARS must be a positive integer.")]
    MaxInput,
    #[error("LANOLIN_ALLOW_PRIVATE_TO_REMOTE must be true or false.")]
    Privacy,
    #[error("Set FORGEJO_TOKEN to a Forgejo access token in the environment.")]
    Token,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Ollama,
    Api,
}

pub struct ProviderConfig {
    pub provider: Provider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub timeout_seconds: f64,
    pub max_input_chars: usize,
    pub allow_private_to_remote: bool,
}

pub struct HostConfig {
    pub url: String,
    pub token: String,
}

fn python_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}')
}

fn printable(c: char) -> bool {
    use GeneralCategory::*;
    c == ' '
        || !matches!(
            get_general_category(c),
            Control
                | Format
                | LineSeparator
                | ParagraphSeparator
                | PrivateUse
                | SpaceSeparator
                | Surrogate
                | Unassigned
        )
}

fn credential(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_graphic())
}

fn number_text(raw: &str) -> Option<String> {
    let mut chars = raw.trim().chars().peekable();
    let mut text = String::new();
    while let Some(c) = chars.next() {
        if c != '_' {
            text.push(c);
        } else if !text.ends_with(|c: char| c.is_ascii_digit())
            || !chars.peek().is_some_and(char::is_ascii_digit)
        {
            return None;
        }
    }
    Some(text)
}

const INVALID_PROVIDER_URL: &str = "LANOLIN_BASE_URL must be a valid HTTP(S) URL.";
const UNSAFE_PROVIDER_URL: &str =
    "LANOLIN_BASE_URL must be an HTTP(S) URL without credentials, query, or fragment.";
const INVALID_HOST_URL: &str = "FORGEJO_URL must be a valid HTTP(S) site URL.";
const UNSAFE_HOST_URL: &str =
    "FORGEJO_URL must be a site URL without credentials, query, or fragment.";

fn site_url(raw: &str, host_token: Option<&str>) -> Result<String, ConfigError> {
    let (invalid, unsafe_url) = if host_token.is_some() {
        (INVALID_HOST_URL, UNSAFE_HOST_URL)
    } else {
        (INVALID_PROVIDER_URL, UNSAFE_PROVIDER_URL)
    };
    let raw = raw.trim_matches(python_space);
    let Some((scheme, tail)) = raw.split_once("://") else {
        return Err(ConfigError::Url(unsafe_url));
    };
    let authority = tail.split(['/', '?', '#']).next().unwrap_or_default();
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || authority.is_empty()
    {
        return Err(ConfigError::Url(unsafe_url));
    }
    let url = Url::parse(raw).map_err(|_| ConfigError::Url(invalid))?;
    if authority.contains('@') || raw.contains(['?', '#']) || raw.chars().any(python_space) {
        return Err(ConfigError::Url(unsafe_url));
    }
    let mut normalized = url.as_str().trim_end_matches('/').to_owned();
    // httpx preserves explicitly supplied default ports.
    if url.port().is_none()
        && let Some((_, port)) = authority.rsplit_once(':')
        && port.parse::<u16>().ok() == url.port_or_known_default()
    {
        normalized.insert_str(url[..url::Position::AfterHost].len(), &format!(":{port}"));
    }
    if host_token.is_some_and(|token| normalized.contains(token)) {
        return Err(ConfigError::Url(unsafe_url));
    }
    Ok(normalized)
}

impl ProviderConfig {
    pub fn from_lookup(env: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |key, default: &str| env(key).unwrap_or_else(|| default.to_owned());
        let provider = match get("LANOLIN_PROVIDER", "ollama")
            .trim_matches(python_space)
            .to_lowercase()
            .as_str()
        {
            "ollama" => Provider::Ollama,
            "api" => Provider::Api,
            _ => return Err(ConfigError::Provider),
        };
        let base_url = site_url(&get("LANOLIN_BASE_URL", ""), None)?;
        if provider == Provider::Api && !base_url.starts_with("https://") {
            return Err(ConfigError::Https);
        }
        let model = get("LANOLIN_MODEL", "")
            .trim_matches(python_space)
            .to_owned();
        if model.is_empty() || !model.chars().all(printable) {
            return Err(ConfigError::Model);
        }
        let api_key = get("LANOLIN_API_KEY", "");
        match (provider, api_key.is_empty()) {
            (Provider::Api, true) => return Err(ConfigError::MissingKey),
            (Provider::Ollama, false) => return Err(ConfigError::UnexpectedKey),
            _ => (),
        }
        if !credential(&api_key) {
            return Err(ConfigError::InvalidKey);
        }
        let timeout_seconds = number_text(&get("LANOLIN_TIMEOUT_SECONDS", "30"))
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0 && v.is_finite())
            .ok_or(ConfigError::Timeout)?;
        let max_input_chars = number_text(&get("LANOLIN_MAX_INPUT_CHARS", "6000"))
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v > 0)
            .ok_or(ConfigError::MaxInput)?;
        let allow_private_to_remote = match get("LANOLIN_ALLOW_PRIVATE_TO_REMOTE", "false")
            .trim_matches(python_space)
            .to_lowercase()
            .as_str()
        {
            "true" => true,
            "false" => false,
            _ => return Err(ConfigError::Privacy),
        };
        Ok(Self {
            provider,
            base_url,
            model,
            api_key,
            timeout_seconds,
            max_input_chars,
            allow_private_to_remote,
        })
    }
}

impl HostConfig {
    pub fn from_lookup(env: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let token = env("FORGEJO_TOKEN").unwrap_or_default();
        if token.is_empty() || !credential(&token) {
            return Err(ConfigError::Token);
        }
        let url = site_url(&env("FORGEJO_URL").unwrap_or_default(), Some(&token))?;
        Ok(Self { url, token })
    }
}

/// Compare deterministic configuration without emitting credentials.
pub fn validate_config(kind: String, env: Value) -> Result<Value, String> {
    let env_type = match &env {
        Value::Array(_) => "list",
        Value::String(_) => "str",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::Null => "",
        Value::Object(_) => "",
    };
    if !env_type.is_empty() {
        return Err(format!(
            "AttributeError: '{env_type}' object has no attribute 'get'"
        ));
    }
    let lookup = |key: &str| env.get(key).and_then(Value::as_str).map(str::to_owned);
    let convert = |error| format!("lanolin.settings.ConfigError: {error}");
    if kind == "host" {
        let config = HostConfig::from_lookup(lookup).map_err(convert)?;
        return Ok(json!({"url": config.url}));
    }
    let config = ProviderConfig::from_lookup(lookup).map_err(convert)?;
    let (provider, model) = match config.provider {
        Provider::Ollama => ("ollama", config.model),
        Provider::Api => ("api", config.model.replace(&config.api_key, "[redacted]")),
    };
    Ok(json!({
        "provider": provider,
        "base_url": config.base_url,
        "model": model,
        "timeout_seconds": config.timeout_seconds,
        "max_input_chars": config.max_input_chars,
        "allow_private_to_remote": config.allow_private_to_remote,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_host_and_rejects_token_in_url() {
        let output = validate_config(
            "host".into(),
            json!({
                "FORGEJO_URL": "https://forgejo.test/prefix/",
                "FORGEJO_TOKEN": "fixture-token"
            }),
        );
        assert_eq!(output, Ok(json!({"url": "https://forgejo.test/prefix"})));
        assert!(
            validate_config(
                "host".into(),
                json!({
                    "FORGEJO_URL": "https://forgejo.test/fixture-token",
                    "FORGEJO_TOKEN": "fixture-token"
                })
            )
            .is_err()
        );
    }

    #[test]
    fn validates_and_redacts_hosted_model_name() {
        let value = validate_config(
            "provider".into(),
            json!({
                "LANOLIN_BASE_URL": "https://provider.test/v1",
                "LANOLIN_MODEL": "model-fixture-key",
                "LANOLIN_PROVIDER": "api",
                "LANOLIN_API_KEY": "fixture-key"
            }),
        )
        .unwrap();
        assert_eq!(value["model"], "model-[redacted]");
        assert_eq!(value["max_input_chars"], 6000);
        assert!(value.get("api_key").is_none());
    }
}
