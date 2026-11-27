use crate::graphql::GraphResult;
use crate::graphql::admin::AuthorizedUserId;
use crate::graphql::shared::auth::{require_authentication, verified_user_id};
use async_graphql::{Context, MergedObject, Object};

#[derive(MergedObject, Default)]
pub struct QueryRoot(DefaultQuery);

#[derive(Default)]
pub struct DefaultQuery;
#[Object(guard = "require_authentication::<AuthorizedUserId>")]
impl DefaultQuery {
    async fn me(&self, ctx: &Context<'_>) -> GraphResult<String> {
        let uid = verified_user_id::<AuthorizedUserId>(ctx)?;
        Ok(uid.to_string())
    }
}
