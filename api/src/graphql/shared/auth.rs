use crate::graphql::GraphResult;
use actix_web::HttpRequest;
use actix_web::http::{header, uri::Authority};
use app::AppResult;
use app::errors::Kind::Unauthorized;
use async_graphql::Context;

pub fn verified_user_id<T: Clone + Send + Sync + 'static>(ctx: &Context<'_>) -> GraphResult<T> {
    match ctx.data_opt::<AppResult<T>>() {
        Some(Ok(id)) => Ok(id.clone()),
        _ => Err(Unauthorized.default().into()),
    }
}

pub fn require_authentication<T: Clone + Send + Sync + 'static>(
    ctx: &Context<'_>,
) -> async_graphql::Result<()> {
    verified_user_id::<T>(ctx).map(|_| ()).map_err(Into::into)
}

pub fn debug_user_id<T: From<String>>(req: &HttpRequest, local_development: bool) -> AppResult<T> {
    if local_development && req.peer_addr().is_some_and(|addr| addr.ip().is_loopback()) {
        let host = req
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<Authority>().ok());
        if host
            .as_ref()
            .map(Authority::host)
            .is_some_and(|value| value.eq_ignore_ascii_case("localhost") || value == "127.0.0.1")
        {
            if let Some(id) = req
                .headers()
                .get("x-debug-user-id")
                .and_then(|value| value.to_str().ok())
                .filter(|value| !value.is_empty())
            {
                return Ok(id.to_string().into());
            }
        }
    }

    Err(Unauthorized.into())
}

#[cfg(test)]
mod tests;
