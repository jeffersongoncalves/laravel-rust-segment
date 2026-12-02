//! Segment client for Laravel for Rust: Tracking API (track, identify, page, batch) and
//! Profile API (user traits and events).

use std::fmt;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use serde_json::{Map, Value, json};

/// Tracking API base URL.
pub const TRACKING_URL: &str = "https://api.segment.io/v1";
/// Profile API base URL.
pub const PROFILE_URL: &str = "https://profiles.segment.com/v1";

/// Package config, read from `SEGMENT_*` env vars.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SegmentConfig {
    /// Source write key, for tracking. `SEGMENT_WRITE_KEY`.
    pub write_key: String,
    /// Profile API access token. `SEGMENT_ACCESS_TOKEN`.
    pub access_token: String,
    /// Default Unify/Personas space. `SEGMENT_SPACE_ID`.
    pub space_id: String,
}

/// A failed call.
#[derive(Debug)]
pub enum SegmentError {
    /// A required setting is empty (`write key`, `access token`, `space ID`); nothing was sent.
    Missing(&'static str),
    /// Segment refused the call. `body` holds the whole JSON body (or `null`).
    Api {
        status: u16,
        message: String,
        body: Value,
    },
    Http(client::Error),
}

impl fmt::Display for SegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(what) => write!(f, "Segment {what} is required for this call."),
            Self::Api { message, .. } => f.write_str(message),
            Self::Http(error) => write!(f, "Segment request failed: {error}"),
        }
    }
}

impl std::error::Error for SegmentError {}

pub type Result<T> = std::result::Result<T, SegmentError>;

/// `properties`/`traits` as an optional field: left out when `null` or empty.
fn non_empty(value: Value) -> Option<Value> {
    match &value {
        Value::Null => None,
        Value::Object(map) if map.is_empty() => None,
        Value::Array(list) if list.is_empty() => None,
        _ => Some(value),
    }
}

fn compact<const N: usize>(pairs: [(&str, Option<Value>); N]) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value)))
            .collect::<Map<_, _>>(),
    )
}

/// Segment client.
#[derive(Debug, Clone, Default)]
pub struct Segment {
    config: SegmentConfig,
}

#[allow(clippy::missing_errors_doc)]
impl Segment {
    #[must_use]
    pub fn new(config: SegmentConfig) -> Self {
        Self { config }
    }

    async fn send(request: PendingRequest) -> Result<Value> {
        let response = request.send().await.map_err(SegmentError::Http)?;
        let body: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            let status = response.status().as_u16();
            let message = body["message"]
                .as_str()
                .or_else(|| body["error"].as_str())
                .map_or_else(
                    || format!("Segment API error (HTTP {status})."),
                    str::to_owned,
                );
            return Err(SegmentError::Api {
                status,
                message,
                body,
            });
        }
        Ok(body)
    }

    /// POSTs a raw Tracking API call (`/track`, `/identify`, `/group`, `/alias`, ...).
    pub async fn tracking(&self, path: &str, body: Value) -> Result<Value> {
        if self.config.write_key.is_empty() {
            return Err(SegmentError::Missing("write key"));
        }
        let request = PendingRequest::new()
            .base_url(TRACKING_URL)
            .accept_json()
            .basic_auth(&self.config.write_key, "")
            .post(path)
            .json(body);
        Self::send(request).await
    }

    pub async fn track(&self, event: &str, user_id: &str, properties: Value) -> Result<Value> {
        let body = compact([
            ("userId", Some(json!(user_id))),
            ("event", Some(json!(event))),
            ("properties", non_empty(properties)),
        ]);
        self.tracking("/track", body).await
    }

    pub async fn identify(&self, user_id: &str, traits: Value) -> Result<Value> {
        let body = compact([
            ("userId", Some(json!(user_id))),
            ("traits", non_empty(traits)),
        ]);
        self.tracking("/identify", body).await
    }

    pub async fn page(
        &self,
        user_id: &str,
        name: Option<&str>,
        properties: Value,
    ) -> Result<Value> {
        let body = compact([
            ("userId", Some(json!(user_id))),
            ("name", name.map(|name| json!(name))),
            ("properties", non_empty(properties)),
        ]);
        self.tracking("/page", body).await
    }

    /// Up to 500 KB of `track`/`identify`/`page`/... messages, each with its own `type`.
    pub async fn batch(&self, messages: Vec<Value>) -> Result<Value> {
        self.tracking("/batch", json!({ "batch": messages })).await
    }

    /// A user's computed traits. `space_id` defaults to `SEGMENT_SPACE_ID`.
    pub async fn profile_traits(&self, user_id: &str, space_id: Option<&str>) -> Result<Value> {
        self.profile(space_id, user_id, "traits").await
    }

    /// A user's recent events. `space_id` defaults to `SEGMENT_SPACE_ID`.
    pub async fn profile_events(&self, user_id: &str, space_id: Option<&str>) -> Result<Value> {
        self.profile(space_id, user_id, "events").await
    }

    async fn profile(
        &self,
        space_id: Option<&str>,
        user_id: &str,
        collection: &str,
    ) -> Result<Value> {
        let space_id = space_id.unwrap_or(&self.config.space_id);
        if space_id.is_empty() {
            return Err(SegmentError::Missing("space ID"));
        }
        if self.config.access_token.is_empty() {
            return Err(SegmentError::Missing("access token"));
        }
        let request = PendingRequest::new()
            .base_url(PROFILE_URL)
            .accept_json()
            .basic_auth(&self.config.access_token, "")
            .get(format!(
                "/spaces/{space_id}/collections/users/profiles/user_id:{user_id}/{collection}"
            ));
        Self::send(request).await
    }
}

/// Reads `SEGMENT_*` env vars and registers a shared [`Segment`].
pub struct SegmentServiceProvider;

impl ServiceProvider for SegmentServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let var = |key: &str| env.get::<String>(key).unwrap_or_default();
        config.set(SegmentConfig {
            write_key: var("SEGMENT_WRITE_KEY"),
            access_token: var("SEGMENT_ACCESS_TOKEN"),
            space_id: var("SEGMENT_SPACE_ID"),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<SegmentConfig>().clone();
        app.instance(Segment::new(config));
    }
}
