use crate::adapter::{UserAuth, UserPrincipal};
use crate::errors::Kind::{BadRequest, Internal, NotFound, Unauthorized};
use crate::infra::jwks::Jwks;
use crate::{AppResult, domain};
use async_graphql::async_trait::async_trait;
use google_identitytoolkit3::api::{
    IdentitytoolkitRelyingpartyDeleteAccountRequest,
    IdentitytoolkitRelyingpartyGetAccountInfoRequest,
};
use google_identitytoolkit3::common::{Delegate, Response, Retry};
use google_identitytoolkit3::{hyper_rustls, hyper_util};
use jsonwebtoken::{DecodingKey, Validation};
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

pub type IdentityToolkit = google_identitytoolkit3::IdentityToolkit<
    hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>,
>;

#[derive(Clone)]
pub struct Adapter {
    identity_toolkit: IdentityToolkit,
    jwks: Arc<Jwks>,
    project_id: String,
}
impl Adapter {
    pub fn new(project_id: String, identity_toolkit: IdentityToolkit) -> Self {
        Self {
            identity_toolkit,
            jwks: Arc::new(Jwks::new(
                "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com".to_string(),
            )),
            project_id,
        }
    }
}

#[async_trait]
impl UserAuth for Adapter {
    async fn verify(&self, token: &str) -> AppResult<domain::user::Id> {
        let token_header = jsonwebtoken::decode_header(token).map_err(BadRequest.from_srcf())?;

        let kid = token_header
            .kid
            .ok_or_else(|| BadRequest.with("kid header missing"))?;
        let jwk = self.jwks.get(&kid).await?;

        let mut validation = Validation::new(jsonwebtoken::Algorithm::RS256);
        validation.set_audience(&[&self.project_id]);
        validation.set_issuer(&[format!(
            "https://securetoken.google.com/{}",
            self.project_id
        )]);
        validation.set_required_spec_claims(&["exp", "aud", "iss", "sub"]);

        let token = jsonwebtoken::decode::<Claims>(
            token,
            &DecodingKey::from_rsa_components(&jwk.n, &jwk.e).map_err(BadRequest.from_srcf())?,
            &validation,
        )
        .map_err(BadRequest.from_srcf())?;

        let now = jsonwebtoken::get_current_timestamp();
        if token.claims.sub.is_empty() || token.claims.iat > now || token.claims.auth_time > now {
            return Err(Unauthorized.default());
        }

        Ok(token.claims.sub.into())
    }

    async fn get(&self, id: &domain::user::Id) -> AppResult<UserPrincipal> {
        let mut request = IdentitytoolkitRelyingpartyGetAccountInfoRequest::default();
        request.local_id = Some(vec![id.as_str().to_string()]);

        let mut delegate = RetryOnTransientError::default();
        let result = self
            .identity_toolkit
            .relyingparty()
            .get_account_info(request)
            .delegate(&mut delegate)
            .doit()
            .await
            .map_err(Internal.from_srcf())?;
        if let Some(users) = result.1.users {
            if users.is_empty() {
                return Err(NotFound.with("user not found"));
            }
            let user = users.into_iter().next().unwrap();
            Ok(UserPrincipal {
                uid: Some(user.local_id.unwrap()),
                email: user.email,
                provider_ids: user
                    .provider_user_info
                    .map(|v| {
                        v.into_iter()
                            .filter_map(|v| v.provider_id)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default(),
                last_login_at: user.last_login_at,
            })
        } else {
            Err(NotFound.with("user not found"))
        }
    }

    async fn delete(&self, id: &domain::user::Id) -> AppResult<()> {
        self.identity_toolkit
            .relyingparty()
            .delete_account(IdentitytoolkitRelyingpartyDeleteAccountRequest {
                local_id: Some(id.as_str().to_string()),
                ..Default::default()
            })
            .doit()
            .await
            .map_err(|v| match v {
                google_identitytoolkit3::Error::BadRequest(_) => NotFound.default(),
                _ => Internal.from_src(v),
            })?;
        Ok(())
    }
}

#[derive(Default)]
struct RetryOnTransientError {
    attempts: u32,
}
impl RetryOnTransientError {
    fn next_backoff(&mut self) -> Retry {
        if self.attempts >= 2 {
            return Retry::Abort;
        }
        self.attempts += 1;
        Retry::After(Duration::from_millis(200 * 2u64.pow(self.attempts)))
    }
}
impl Delegate for RetryOnTransientError {
    fn http_error(&mut self, _err: &hyper_util::client::legacy::Error) -> Retry {
        self.next_backoff()
    }

    fn http_failure(&mut self, res: &Response, _err: Option<&serde_json::Value>) -> Retry {
        if res.status().is_server_error() || res.status().as_u16() == 429 {
            self.next_backoff()
        } else {
            Retry::Abort
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Claims {
    sub: String,
    iat: u64,
    auth_time: u64,
}
