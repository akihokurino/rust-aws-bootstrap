mod graphql;
mod playground;

use crate::playground::my_playground_source;
use actix_cors::Cors;
use actix_web::http::header;
use actix_web::web::Data;
use actix_web::{App, HttpRequest, HttpResponse, HttpServer, guard, web};
use async_graphql::Request;
use async_graphql::http::GraphQLPlaygroundConfig;
use async_graphql_actix_web::GraphQLResponse;

const MAX_GRAPHQL_BODY_SIZE: usize = 256 * 1024;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let app = match app::app().await {
        Ok(res) => res,
        Err(err) => {
            panic!("Failed to initialize app: {:?}", err);
        }
    };

    let _sentry = app.error_notifier.init();
    app::init_log();

    let user_api_handler = graphql::service::HttpHandler::new(app.clone()).await;
    let admin_api_handler = graphql::admin::HttpHandler::new(app.clone()).await;
    let port = app.env.port.clone();
    let local_development = app.env.is_local_development();
    let cors_allowed_origins = app.env.cors_allowed_origins.clone();

    let app_factory = move || {
        let mut cors = Cors::default()
            .allowed_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .allowed_methods(["POST"])
            .max_age(3600);
        for origin in &cors_allowed_origins {
            cors = cors.allowed_origin(origin);
        }

        let mut app = App::new()
            .wrap(cors)
            .app_data(web::JsonConfig::default().limit(MAX_GRAPHQL_BODY_SIZE))
            .app_data(Data::new(user_api_handler.clone()))
            .app_data(Data::new(admin_api_handler.clone()))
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

        if local_development {
            for path in ["/api", "/api/admin"] {
                app = app.service(
                    web::resource(format!("{}/playground", path))
                        .guard(guard::Get())
                        .to(move || async move { handle_playground(&format!("{}/graphql", path)) }),
                );
            }
        }

        app
    };

    if app.env.with_lambda {
        tracing::info!("listen as lambda function");
        lambda_web::run_actix_on_lambda(app_factory)
            .await
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))
    } else {
        tracing::info!("listen as http server on port {}", port);
        HttpServer::new(app_factory)
            .bind(format!("127.0.0.1:{}", port))?
            .run()
            .await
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
