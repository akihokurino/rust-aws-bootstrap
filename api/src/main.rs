use actix_web::HttpServer;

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

    let port = app.env.port.clone();
    let application = api::Application::new(app.clone()).await;
    let app_factory = move || application.build();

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
