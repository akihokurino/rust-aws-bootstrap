mod graphql;
mod playground;

use crate::playground::my_playground_source;
use actix_cors::Cors;
use actix_web::body::{BoxBody, EitherBody};
use actix_web::dev::{ServiceFactory, ServiceRequest, ServiceResponse};
use actix_web::http::header;
use actix_web::web::Data;
use actix_web::{App, HttpRequest, HttpResponse, guard, web};
use async_graphql::Request;
use async_graphql::http::GraphQLPlaygroundConfig;
use async_graphql_actix_web::GraphQLResponse;

const MAX_GRAPHQL_BODY_SIZE: usize = 256 * 1024;

#[derive(Clone)]
pub struct Application {
    user_api_handler: graphql::service::HttpHandler,
    admin_api_handler: graphql::admin::HttpHandler,
    local_development: bool,
    cors_allowed_origins: Vec<String>,
}

impl Application {
    pub async fn new(app: app::App) -> Self {
        Self {
            user_api_handler: graphql::service::HttpHandler::new(app.clone()).await,
            admin_api_handler: graphql::admin::HttpHandler::new(app.clone()).await,
            local_development: app.env.is_local_development(),
            cors_allowed_origins: app.env.cors_allowed_origins.clone(),
        }
    }

    pub fn build(
        &self,
    ) -> App<
        impl ServiceFactory<
            ServiceRequest,
            Config = (),
            Response = ServiceResponse<EitherBody<BoxBody>>,
            Error = actix_web::Error,
            InitError = (),
        >
        + 'static
        + use<>,
    > {
        let mut cors = Cors::default()
            .allowed_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .allowed_methods(["POST"])
            .max_age(3600);
        for origin in &self.cors_allowed_origins {
            cors = cors.allowed_origin(origin);
        }

        let mut app = App::new()
            .wrap(cors)
            .app_data(web::JsonConfig::default().limit(MAX_GRAPHQL_BODY_SIZE))
            .app_data(Data::new(self.user_api_handler.clone()))
            .app_data(Data::new(self.admin_api_handler.clone()))
            .service(
                web::resource("/api/graphql")
                    .guard(guard::Post())
                    .to(user_api_graphql_route),
            )
            .service(
                web::resource("/api/admin/graphql")
                    .guard(guard::Post())
                    .to(admin_api_graphql_route),
            );

        if self.local_development {
            for path in ["/api", "/api/admin"] {
                app = app.service(
                    web::resource(format!("{}/playground", path))
                        .guard(guard::Get())
                        .to(move || async move { handle_playground(&format!("{}/graphql", path)) }),
                );
            }
        }

        app
    }
}

async fn user_api_graphql_route(
    handler: Data<graphql::service::HttpHandler>,
    http_req: HttpRequest,
    gql_req: web::Json<Request>,
) -> GraphQLResponse {
    handler.handle(http_req, gql_req.into_inner()).await
}

async fn admin_api_graphql_route(
    handler: Data<graphql::admin::HttpHandler>,
    http_req: HttpRequest,
    gql_req: web::Json<Request>,
) -> GraphQLResponse {
    handler.handle(http_req, gql_req.into_inner()).await
}

fn handle_playground(path: &str) -> actix_web::Result<HttpResponse> {
    Ok(HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(my_playground_source(GraphQLPlaygroundConfig::new(&path))))
}
