use crate::AppResult;
use crate::errors::Kind::{Internal, Unauthorized};
use reqwest::header::{AGE, CACHE_CONTROL};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const RETRY_INTERVAL: Duration = Duration::from_secs(1);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_CACHE_AGE: Duration = Duration::from_secs(60 * 60);

pub struct Jwks {
    client: reqwest::Client,
    url: String,
    cache: RwLock<KeyCache>,
    next_refresh: Mutex<Instant>,
}

struct KeyCache {
    keys: HashMap<String, Jwk>,
    expires_at: Instant,
}

impl Jwks {
    pub fn new(url: String) -> Self {
        let now = Instant::now();
        Self {
            client: reqwest::Client::new(),
            url,
            cache: RwLock::new(KeyCache {
                keys: HashMap::new(),
                expires_at: now,
            }),
            next_refresh: Mutex::new(now),
        }
    }

    pub async fn get(&self, kid: &str) -> AppResult<Jwk> {
        if let Some(key) = self.cached_key(kid) {
            return Ok(key);
        }

        let mut next_refresh = self.next_refresh.lock().await;
        if let Some(key) = self.cached_key(kid) {
            return Ok(key);
        }

        if Instant::now() < *next_refresh {
            return Err(Unauthorized.default());
        }

        *next_refresh = Instant::now() + REQUEST_TIMEOUT + RETRY_INTERVAL;
        let refreshed = self.fetch().await;
        let now = Instant::now();
        *next_refresh = now + RETRY_INTERVAL;
        let (keys, cache_age) = refreshed?;
        let key = keys.get(kid).cloned();
        *self.cache.write().unwrap() = KeyCache {
            keys,
            expires_at: now + cache_age,
        };
        *next_refresh = now + cache_age.clamp(RETRY_INTERVAL, MIN_REFRESH_INTERVAL);
        key.ok_or_else(|| Unauthorized.default())
    }

    fn cached_key(&self, kid: &str) -> Option<Jwk> {
        let cache = self.cache.read().unwrap();
        if Instant::now() < cache.expires_at {
            return cache.keys.get(kid).cloned();
        }
        None
    }

    async fn fetch(&self) -> AppResult<(HashMap<String, Jwk>, Duration)> {
        let response = self
            .client
            .get(&self.url)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(Internal.from_srcf())?;

        let cache_age = response
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value.split(',').find_map(|directive| {
                    directive
                        .trim()
                        .strip_prefix("max-age=")?
                        .trim_matches('"')
                        .parse::<u64>()
                        .ok()
                })
            })
            .map(Duration::from_secs)
            .unwrap_or(MAX_CACHE_AGE);
        let age = response
            .headers()
            .get(AGE)
            .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
            .map(Duration::from_secs)
            .unwrap_or_default();

        let keys = response
            .json::<KeyResponse>()
            .await
            .map_err(Internal.from_srcf())?
            .keys
            .into_iter()
            .map(|key| (key.kid.clone(), key))
            .collect();

        Ok((keys, cache_age.saturating_sub(age).min(MAX_CACHE_AGE)))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Jwk {
    pub e: String,
    pub n: String,
    pub kid: String,
}

#[derive(Deserialize)]
struct KeyResponse {
    keys: Vec<Jwk>,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use tests::seed_cached_key;
