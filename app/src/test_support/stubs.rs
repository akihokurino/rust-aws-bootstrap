use crate::AppResult;
use crate::adapter::{
    AdminAuth, HeadObjectResponse, Mail, RemoteFunction, Storage, TaskQueue, UserAuth,
    UserPrincipal,
};
use crate::domain::types::{asset_key::AssetKey, email::Email};
use crate::domain::{admin_user, user};
use crate::errors::Kind::Unauthorized;
use async_trait::async_trait;
use bytes::Bytes;
use http::Uri;
use serde_json::Value;

pub(super) struct Auth;

#[async_trait]
impl UserAuth for Auth {
    async fn verify(&self, token: &str) -> AppResult<user::Id> {
        match token {
            "alice-token" => Ok("alice".into()),
            "bob-token" => Ok("bob".into()),
            _ => Err(Unauthorized.default()),
        }
    }

    async fn get(&self, _: &user::Id) -> AppResult<UserPrincipal> {
        panic!("unexpected auth lookup")
    }

    async fn delete(&self, _: &user::Id) -> AppResult<()> {
        panic!("unexpected auth deletion")
    }
}

#[async_trait]
impl AdminAuth for Auth {
    async fn verify(&self, token: &str) -> AppResult<admin_user::User> {
        if token == "admin-token" {
            Ok(admin_user::User {
                id: "operator".into(),
                email: "operator@example.test".to_string().try_into().unwrap(),
            })
        } else {
            Err(Unauthorized.default())
        }
    }

    async fn get(&self, _: &admin_user::Id) -> AppResult<admin_user::User> {
        panic!("unexpected admin lookup")
    }

    async fn create(&self, _: admin_user::Id, _: Email) -> AppResult<()> {
        panic!("unexpected admin creation")
    }

    async fn delete(&self, _: &admin_user::Id) -> AppResult<()> {
        panic!("unexpected admin deletion")
    }
}

pub(super) struct Services;

#[async_trait]
impl Storage for Services {
    async fn presign_for_upload(&self, _: &AssetKey) -> AppResult<Uri> {
        Ok(Uri::from_static("https://storage.example.test/upload"))
    }

    async fn presign_for_get(&self, _: &AssetKey) -> AppResult<Uri> {
        Ok(Uri::from_static("https://storage.example.test/download"))
    }

    async fn download_object(&self, _: &AssetKey) -> AppResult<Bytes> {
        panic!("unexpected download")
    }

    async fn head_object(&self, _: &AssetKey) -> AppResult<HeadObjectResponse> {
        panic!("unexpected storage lookup")
    }

    async fn copy_object(&self, _: &AssetKey, _: &AssetKey) -> AppResult<()> {
        panic!("unexpected copy")
    }

    async fn delete_object(&self, _: &AssetKey) -> AppResult<()> {
        panic!("unexpected deletion")
    }
}

#[async_trait]
impl Mail for Services {
    async fn send_text(&self, _: Email, _: &str, _: &str) -> AppResult<()> {
        panic!("unexpected mail")
    }
}

#[async_trait]
impl TaskQueue for Services {
    async fn publish(&self, _: Value, _: &str) -> AppResult<()> {
        panic!("unexpected publish")
    }
}

#[async_trait]
impl RemoteFunction for Services {
    async fn invoke(&self, _: Value, _: &str) -> AppResult<Value> {
        panic!("unexpected invocation")
    }
}
