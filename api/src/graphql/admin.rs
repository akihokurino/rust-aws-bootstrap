mod query;

use crate::graphql::admin::query::QueryRoot;
use crate::graphql::shared::auth;
use crate::graphql::shared::schema::new_schema_builder;
use actix_web::HttpRequest;
use actix_web::http::header::HeaderValue;
use app::adapter::AdminAuth;
use app::errors::Kind::BadRequest;
use app::{AppResult, domain};
use async_graphql::{EmptyMutation, EmptySubscription, Request};
use async_graphql_actix_web::GraphQLResponse;
use std::sync::Arc;

type AuthorizedUserId = domain::admin_user::Id;

pub type Schema = async_graphql::Schema<QueryRoot, EmptyMutation, EmptySubscription>;

#[derive(Clone)]
pub struct HttpHandler {
    schema: Schema,
    auth: Arc<dyn AdminAuth>,
    local_development: bool,
}

impl HttpHandler {
    pub async fn new(app: app::App) -> Self {
        let schema = new_schema_builder(app.clone(), QueryRoot::default(), EmptyMutation).finish();

        HttpHandler {
            schema,
            auth: app.admin_auth,
            local_development: app.env.is_local_development(),
        }
    }

    pub async fn handle(&self, http_req: HttpRequest, gql_req: Request) -> GraphQLResponse {
        let user_id = match http_req.headers().get("authorization") {
            Some(hv) => verify_token(self.auth.as_ref(), hv).await,
            None => auth::debug_user_id(&http_req, self.local_development),
        };

        self.schema.execute(gql_req.data(user_id)).await.into()
    }
}

async fn verify_token(auth: &dyn AdminAuth, hv: &HeaderValue) -> AppResult<AuthorizedUserId> {
    let token_str = hv
        .to_str()
        .map_err(BadRequest.from_srcf())?
        .strip_prefix("Bearer ")
        .ok_or_else(|| BadRequest.with("invalid authorization header"))?;

    let user = auth.verify(token_str).await?;
    Ok(user.id.into())
}
