use app::errors::Kind;
use app::jwt::JWT;
use serde_json::{Value, json};

#[test]
fn verifies_only_current_tokens_signed_with_the_expected_key() {
    let signer = JWT::new("test-only-session-key".into());
    let other_signer = JWT::new("other-test-only-key".into());
    let now = jsonwebtoken::get_current_timestamp();
    let claims = json!({"sub":"alice","purpose":"example"});
    let valid = signer
        .generate_verification_token(claims.clone(), now, 600)
        .unwrap();
    assert_eq!(signer.verify_token::<Value>(&valid).unwrap(), claims);
    let expired = signer
        .generate_verification_token(claims, now - 600, 0)
        .unwrap();
    for (verifier, token) in [
        (&signer, expired.as_str()),
        (&other_signer, valid.as_str()),
        (&signer, "invalid"),
    ] {
        assert_eq!(
            verifier.verify_token::<Value>(token).unwrap_err().kind,
            Kind::BadRequest
        );
    }
}
