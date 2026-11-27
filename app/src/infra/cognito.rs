mod types;

use std::sync::Arc;

use async_graphql::async_trait::async_trait;
use aws_sdk_cognitoidentityprovider::error::SdkError;
use aws_sdk_cognitoidentityprovider::operation::admin_get_user::AdminGetUserOutput;
use aws_sdk_cognitoidentityprovider::types::AttributeType;
use jsonwebtoken::{DecodingKey, Validation};

use crate::AppResult;
use crate::adapter::{AdminAuth, UserAuth, UserPrincipal};
use crate::domain::types::email::Email;
use crate::domain::{admin_user, user};
use crate::errors::Kind::*;
use crate::infra::jwks::Jwks;

#[derive(Clone)]
pub struct Adapter {
    client: aws_sdk_cognitoidentityprovider::Client,
    jwks: Arc<Jwks>,
    user_pool_id: String,
    client_id: Option<String>,
    issuer: String,
}

impl Adapter {
    pub fn new(
        client: aws_sdk_cognitoidentityprovider::Client,
        user_pool_id: String,
        client_id: Option<String>,
    ) -> Self {
        let region = user_pool_id
            .split_once('_')
            .map_or("", |(region, _)| region);
        let issuer = format!(
            "https://cognito-idp.{}.amazonaws.com/{}",
            region, user_pool_id
        );
        Self {
            client,
            jwks: Arc::new(Jwks::new(format!("{}/.well-known/jwks.json", issuer))),
            user_pool_id,
            client_id,
            issuer,
        }
    }

    async fn verify_id_token(&self, token: &str) -> AppResult<types::Claims> {
        let client_id = self
            .client_id
            .as_deref()
            .ok_or_else(|| Unauthorized.default())?;
        let token_header = jsonwebtoken::decode_header(token).map_err(BadRequest.from_srcf())?;

        let kid = token_header
            .kid
            .ok_or_else(|| BadRequest.with("kid header missing"))?;

        let jwk = self.jwks.get(&kid).await?;

        let mut validation = Validation::new(jsonwebtoken::Algorithm::RS256);
        validation.set_audience(&[client_id]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_required_spec_claims(&["exp", "aud", "iss"]);

        let claims = jsonwebtoken::decode::<types::Claims>(
            token,
            &DecodingKey::from_rsa_components(&jwk.n, &jwk.e).map_err(BadRequest.from_srcf())?,
            &validation,
        )
        .map_err(BadRequest.from_srcf())
        .map(|v| v.claims)?;

        if claims.get_str_val("token_use").as_deref() != Some("id") {
            return Err(Unauthorized.default());
        }

        Ok(claims)
    }

    async fn get_user(&self, username: &str) -> AppResult<AdminGetUserOutput> {
        self.client
            .admin_get_user()
            .user_pool_id(&self.user_pool_id)
            .username(username)
            .send()
            .await
            .map_err(|e| match &e {
                SdkError::ServiceError(v) if v.err().is_user_not_found_exception() => {
                    NotFound.default()
                }
                _ => Internal.from_src(e),
            })
    }
}

#[async_trait]
impl AdminAuth for Adapter {
    async fn verify(&self, token: &str) -> AppResult<admin_user::User> {
        let claims = self.verify_id_token(token).await?;
        let username = claims
            .username()
            .ok_or_else(|| BadRequest.with("username missing"))?;
        let email = claims
            .email()
            .ok_or_else(|| BadRequest.with("email missing"))?;

        Ok(admin_user::User {
            id: username.into(),
            email: email.try_into().map_err(BadRequest.withf())?,
        })
    }

    async fn get(&self, id: &admin_user::Id) -> AppResult<admin_user::User> {
        let response = self.get_user(id.as_str()).await?;

        let username = response.username().to_string();
        let attrs = response.user_attributes.unwrap_or_default();
        let mut email: Option<String> = None;
        for attr in attrs {
            if attr.name == "email" {
                email = attr.value;
            }
        }

        Ok(admin_user::User {
            id: username.into(),
            email: email
                .ok_or_else(|| Internal.with("email missing"))?
                .try_into()
                .map_err(Internal.withf())?,
        })
    }

    async fn create(&self, id: admin_user::Id, email: Email) -> AppResult<()> {
        let email_str: String = email.into();
        self.client
            .admin_create_user()
            .user_pool_id(self.user_pool_id.clone())
            .username(id.as_str().to_string())
            .set_user_attributes(Some(
                [("email", email_str), ("email_verified", "true".to_string())]
                    .map(|(k, v)| AttributeType::builder().name(k).value(v).build().unwrap())
                    .into(),
            ))
            .send()
            .await
            .map_err(Internal.from_srcf())?;

        Ok(())
    }

    async fn delete(&self, id: &admin_user::Id) -> AppResult<()> {
        self.client
            .admin_delete_user()
            .user_pool_id(self.user_pool_id.clone())
            .username(id.as_str().to_string())
            .send()
            .await
            .map_err(Internal.from_srcf())?;
        Ok(())
    }
}

#[async_trait]
impl UserAuth for Adapter {
    async fn verify(&self, token: &str) -> AppResult<user::Id> {
        let claims = self.verify_id_token(token).await?;
        let sub = claims
            .get_str_val("sub")
            .filter(|sub| !sub.is_empty())
            .ok_or_else(|| Unauthorized.default())?;
        let now = jsonwebtoken::get_current_timestamp();
        for claim in ["iat", "auth_time"] {
            let timestamp = claims
                .get(claim)
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| Unauthorized.default())?;
            if timestamp > now {
                return Err(Unauthorized.default());
            }
        }

        Ok(sub.into())
    }

    async fn get(&self, id: &user::Id) -> AppResult<UserPrincipal> {
        let response = self.get_user(id.as_str()).await?;
        let attrs = response.user_attributes();
        let get_attr = |name| {
            attrs
                .iter()
                .find(|attr| attr.name() == name)
                .and_then(AttributeType::value)
                .map(str::to_owned)
        };
        let uid = get_attr("sub").ok_or_else(|| Internal.with("sub missing"))?;

        Ok(UserPrincipal {
            uid: Some(uid),
            email: get_attr("email"),
            ..Default::default()
        })
    }

    async fn delete(&self, id: &user::Id) -> AppResult<()> {
        self.client
            .admin_delete_user()
            .user_pool_id(&self.user_pool_id)
            .username(id.as_str())
            .send()
            .await
            .map_err(|e| match &e {
                SdkError::ServiceError(v) if v.err().is_user_not_found_exception() => {
                    NotFound.default()
                }
                _ => Internal.from_src(e),
            })?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "auth_contract.rs"]
mod tests;

#[cfg(test)]
mod auth_fixture;
