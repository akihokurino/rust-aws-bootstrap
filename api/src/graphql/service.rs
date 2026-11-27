mod mutation;
mod query;
mod types;

use crate::graphql::GraphResult;
use crate::graphql::service::mutation::MutationRoot;
use crate::graphql::service::query::QueryRoot;
use crate::graphql::shared::auth;
use crate::graphql::shared::schema::new_schema_builder;
use actix_web::HttpRequest;
use actix_web::http::header::HeaderValue;
use app::AppResult;
use app::adapter::UserAuth;
use app::domain;
use app::errors::Kind::BadRequest;
use app::errors::Kind::Unauthorized;
use app::errors::NotFoundToNone;
use async_graphql::{Context, EmptySubscription, Request};
use async_graphql_actix_web::GraphQLResponse;
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::OnceCell;

type AuthorizedUserId = domain::user::Id;
type AuthorizedUser = OnceCell<domain::user::User>;

#[async_trait]
trait AppContext {
    fn verified_user_id(&self) -> GraphResult<AuthorizedUserId>;
    async fn verified_user(&self) -> GraphResult<domain::user::User>;
}
#[async_trait]
impl<'a> AppContext for Context<'_> {
    fn verified_user_id(&self) -> GraphResult<AuthorizedUserId> {
        auth::verified_user_id(self)
    }

    async fn verified_user(&self) -> GraphResult<domain::user::User> {
        let cell = self.data::<AuthorizedUser>()?;

        cell.get_or_try_init(|| async {
            let verified_user_id = self.verified_user_id()?;
            let app = self.data::<app::App>()?;

            let me = app
                .user_repository
                .get(app.db_session.conn(), &verified_user_id)
                .await
                .not_found_to_none()?;
            match me {
                None => Err(Unauthorized.with("ユーザーが存在しません").into()),
                Some(v) => Ok(v),
            }
        })
        .await
        .cloned()
    }
}

pub type Schema = async_graphql::Schema<QueryRoot, MutationRoot, EmptySubscription>;

#[derive(Clone)]
pub struct HttpHandler {
    schema: Schema,
    auth: Option<Arc<dyn UserAuth>>,
    local_development: bool,
}

impl HttpHandler {
    pub async fn new(app: app::App) -> Self {
        let schema =
            new_schema_builder(app.clone(), QueryRoot::default(), MutationRoot::default()).finish();

        HttpHandler {
            schema,
            auth: app.user_auth,
            local_development: app.env.is_local_development(),
        }
    }

    pub async fn handle(&self, http_req: HttpRequest, gql_req: Request) -> GraphQLResponse {
        let user_id = match (http_req.headers().get("authorization"), self.auth.as_ref()) {
            (Some(hv), Some(auth)) => verify_token(auth.as_ref(), hv).await,
            (None, _) => auth::debug_user_id(&http_req, self.local_development),
            (Some(_), None) => Err(Unauthorized.into()),
        };

        let gql_req = gql_req.data(user_id).data(AuthorizedUser::new());

        self.schema.execute(gql_req).await.into()
    }
}

async fn verify_token(auth: &dyn UserAuth, hv: &HeaderValue) -> AppResult<AuthorizedUserId> {
    let token_str = hv
        .to_str()
        .map_err(BadRequest.from_srcf())?
        .strip_prefix("Bearer ")
        .ok_or_else(|| BadRequest.with("invalid authorization header"))?;

    let uid = auth.verify(token_str).await?;
    Ok(uid)
}
