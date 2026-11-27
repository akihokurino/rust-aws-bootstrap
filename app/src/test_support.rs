mod rollback;
mod stubs;

use crate::adapter::DBSession;
use crate::env::Env;
use crate::infra::rdb::{repository, session_manager::SessionManager};
use migration::MigratorTrait;
use std::sync::Arc;
use tokio::sync::OnceCell;

pub async fn application() -> crate::App {
    static MIGRATED: OnceCell<()> = OnceCell::const_new();
    let port: u16 = std::env::var("BOOTSTRAP_TEST_DB_PORT")
        .expect("run mise run test:integration")
        .parse()
        .expect("invalid test database port");
    let database_url = format!("postgresql://postgres:postgres@127.0.0.1:{port}/bootstrap_test");
    let db_session = Arc::new(SessionManager::new(&database_url).await.unwrap());
    MIGRATED
        .get_or_init(|| async {
            migration::Migrator::up(db_session.db(), None)
                .await
                .unwrap()
        })
        .await;
    let services = Arc::new(stubs::Services);
    let auth = Arc::new(stubs::Auth);
    crate::App {
        env: Env {
            env: "prod".into(),
            port: "0".into(),
            with_lambda: false,
            cors_allowed_origins: vec!["https://app.example.test".into()],
            database_url,
            s3_bucket_name: String::new(),
            from_email_address: String::new(),
            sns_async_task_topic_arn: String::new(),
            sqs_async_task_queue_url: String::new(),
            sync_task_lambda_arn: String::new(),
            cognito_user_pool_id: None,
            cognito_user_client_id: None,
            cognito_admin_user_pool_id: String::new(),
            cognito_admin_client_id: None,
            cloudfront_domain: None,
            cloudfront_key_pair_id: None,
            cloudfront_private_key: None,
            sentry_dsn: String::new(),
        },
        error_notifier: Arc::new(crate::infra::sentry::Adapter::new(
            sentry::Client::from_config(sentry::ClientOptions::default()),
            true,
        )),
        admin_auth: auth.clone(),
        user_auth: Some(auth),
        storage: services.clone(),
        mail: services.clone(),
        sns_task_queue: services.clone(),
        sqs_task_queue: services.clone(),
        remote_function: services,
        db_session,
        user_repository: Arc::new(repository::user::Repository::new()),
        order_repository: Arc::new(repository::order::Repository::new()),
        order_detail_repository: Arc::new(rollback::RejectDetail(
            repository::order_detail::Repository::new(),
        )),
        image_cdn: None,
    }
}

pub async fn stored_detail_names(app: &crate::App) -> Vec<String> {
    app.order_detail_repository
        .find(app.db_session.conn())
        .await
        .unwrap()
        .into_iter()
        .map(|detail| detail.product_name.to_string())
        .collect()
}
