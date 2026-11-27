use super::Adapter;
use crate::infra::jwks::seed_cached_key;
use aws_sdk_cognitoidentityprovider::config::{Config, Region};
use std::sync::Arc;

pub(super) const REJECTED_CLAIMS: &[(&str, &str)] = &[("token_use", "access")];

pub(super) fn adapter() -> (Adapter, String, &'static str) {
    let region = "ap-northeast-1";
    let client = aws_sdk_cognitoidentityprovider::Client::from_conf(
        Config::builder()
            .behavior_version_latest()
            .region(Region::new(region))
            .build(),
    );
    let mut adapter = Adapter::new(
        client,
        "ap-northeast-1_testpool".into(),
        Some("test-client".into()),
    );
    adapter.jwks = Arc::new(seed_cached_key(
        serde_json::from_str(include_str!(
            "../../../tests/fixtures/test-only-rsa.jwk.json"
        ))
        .unwrap(),
    ));
    (
        adapter,
        "https://cognito-idp.ap-northeast-1.amazonaws.com/ap-northeast-1_testpool".into(),
        "test-client",
    )
}
