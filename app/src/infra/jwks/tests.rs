use super::Jwks;
use crate::errors::Kind;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const KEYS: &str = r#"{"keys":[{"kid":"test-key","n":"AQ","e":"AQAB"}]}"#;

async fn client(status: &str, headers: &str, body: &str) -> Jwks {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
        body.len()
    );
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            if stream.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                break;
            }
        }
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    let mut jwks = Jwks::new(format!("http://{address}/jwks"));
    jwks.client = reqwest::Client::builder().no_proxy().build().unwrap();
    jwks
}

#[tokio::test]
async fn concurrent_requests_share_one_refresh_and_reject_an_unknown_key() {
    let keys = client("200 OK", "Cache-Control: max-age=60\r\n", KEYS).await;
    let (first, second) = tokio::try_join!(keys.get("test-key"), keys.get("test-key")).unwrap();
    assert_eq!(first.kid, "test-key");
    assert_eq!(second.n, "AQ");
    assert_eq!(
        keys.get("unknown").await.unwrap_err().kind,
        Kind::Unauthorized
    );
    assert_eq!(keys.get("test-key").await.unwrap().e, "AQAB");
}

#[tokio::test]
async fn a_cache_entry_with_no_remaining_age_is_not_reused() {
    let keys = client("200 OK", "Cache-Control: max-age=1\r\nAge: 1\r\n", KEYS).await;
    assert_eq!(keys.get("test-key").await.unwrap().kid, "test-key");
    assert_eq!(
        keys.get("test-key").await.unwrap_err().kind,
        Kind::Unauthorized
    );
}

#[tokio::test]
async fn an_http_failure_never_returns_a_signing_key() {
    let keys = client("503 Service Unavailable", "", "").await;
    assert_eq!(keys.get("test-key").await.unwrap_err().kind, Kind::Internal);
    assert_eq!(
        keys.get("test-key").await.unwrap_err().kind,
        Kind::Unauthorized
    );
}

pub(crate) fn seed_cached_key(key: super::Jwk) -> Jwks {
    let mut jwks = Jwks::new("http://127.0.0.1:1/unused".into());
    let expires_at = super::Instant::now() + super::Duration::from_secs(600);
    let cache = jwks.cache.get_mut().unwrap();
    cache.keys.insert(key.kid.clone(), key);
    cache.expires_at = expires_at;
    *jwks.next_refresh.get_mut() = expires_at;
    jwks
}
