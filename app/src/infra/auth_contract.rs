use crate::adapter::UserAuth;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use serde_json::{Value, json};

fn token(claims: &Value, kid: &str) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(kid.to_string());
    let key = EncodingKey::from_rsa_pem(include_bytes!("../../tests/fixtures/test-only-rsa.pem"))
        .unwrap();
    encode(&header, claims, &key).unwrap()
}

#[tokio::test]
async fn verifies_identity_and_rejects_tokens_for_the_wrong_trust_domain() {
    let (auth, issuer, audience) = super::auth_fixture::adapter();
    let now = get_current_timestamp();
    let valid = json!({
        "iss": issuer, "aud": audience, "sub": "alice",
        "exp": now + 600, "iat": now, "auth_time": now, "token_use": "id",
    });
    let accepted = token(&valid, "test-only");
    assert_eq!(
        UserAuth::verify(&auth, &accepted).await.unwrap().as_str(),
        "alice"
    );

    for (name, invalid_value) in [
        ("iss", json!("https://wrong-issuer.example.test")),
        ("aud", json!("wrong-audience")),
        ("exp", json!(now - 600)),
        ("iat", json!(now + 600)),
        ("auth_time", json!(now + 600)),
        ("sub", json!("")),
    ] {
        let mut claims = valid.clone();
        claims[name] = invalid_value;
        assert!(
            UserAuth::verify(&auth, &token(&claims, "test-only"))
                .await
                .is_err(),
            "{name}"
        );
    }

    assert!(
        UserAuth::verify(&auth, &token(&valid, "unknown-key"))
            .await
            .is_err()
    );
    for required in ["iss", "aud", "exp", "sub"] {
        let mut claims = valid.clone();
        claims.as_object_mut().unwrap().remove(required);
        assert!(
            UserAuth::verify(&auth, &token(&claims, "test-only"))
                .await
                .is_err(),
            "{required}"
        );
    }
    for &(name, invalid_value) in super::auth_fixture::REJECTED_CLAIMS {
        let mut claims = valid.clone();
        claims[name] = json!(invalid_value);
        assert!(
            UserAuth::verify(&auth, &token(&claims, "test-only"))
                .await
                .is_err(),
            "{name}={invalid_value}"
        );
    }

    let (body, _) = accepted.rsplit_once('.').unwrap();
    assert!(
        UserAuth::verify(&auth, &format!("{body}.AAAA"))
            .await
            .is_err()
    );
}
