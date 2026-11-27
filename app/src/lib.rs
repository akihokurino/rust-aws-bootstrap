use crate::adapter::{
    AdminAuth, DBSession, ErrorNotifier, ImageCdn, Mail, RemoteFunction, Storage, TaskQueue,
    UserAuth,
};
use crate::domain::order::OrderRepository;
use crate::domain::order::detail::OrderDetailRepository;
use crate::domain::user::UserRepository;
use crate::errors::AppError;
use crate::errors::Kind::Internal;
use crate::infra::sentry as sentry_adapter;
use crate::infra::{cloudfront, cognito, ssm};
use aws_config::BehaviorVersion;
use infra::rdb::{repository, session_manager};
use infra::{lambda, s3, sns, sqs};
#[allow(unused)]
use once_cell;
use sentry::types::Dsn;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::{Mutex, OnceCell};

pub mod adapter;
pub mod domain;
mod env;
pub mod errors;
mod infra;
pub mod jwt;
pub mod util;

#[cfg(feature = "integration-tests")]
#[doc(hidden)]
pub mod test_support;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Clone)]
pub struct App {
    pub env: env::Env,
    pub storage: Arc<dyn Storage>,
    pub mail: Arc<dyn Mail>,
    pub error_notifier: Arc<dyn ErrorNotifier>,
    pub admin_auth: Arc<dyn AdminAuth>,
    pub sns_task_queue: Arc<dyn TaskQueue>,
    pub sqs_task_queue: Arc<dyn TaskQueue>,
    pub remote_function: Arc<dyn RemoteFunction>,
    pub db_session: Arc<dyn DBSession>,
    pub user_repository: Arc<dyn UserRepository>,
    pub order_repository: Arc<dyn OrderRepository>,
    pub order_detail_repository: Arc<dyn OrderDetailRepository>,

    pub image_cdn: Option<Arc<dyn ImageCdn>>,
    pub user_auth: Option<Arc<dyn UserAuth>>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

static APP: OnceCell<App> = OnceCell::const_new();
static INIT_LOCK: Mutex<()> = Mutex::const_new(());

pub async fn app() -> AppResult<&'static App> {
    if let Some(r) = APP.get() {
        return Ok(r);
    }

    let _guard = INIT_LOCK.lock().await;
    if let Some(r) = APP.get() {
        return Ok(r);
    }

    let aws_config = aws_config::defaults(BehaviorVersion::latest()).load().await;
    let ssm_parameter_name =
        std::env::var("SSM_DOTENV_PARAMETER_NAME").expect("SSM_DOTENV_PARAMETER_NAME should set");
    let ssm = ssm::Adapter::new(aws_sdk_ssm::Client::new(&aws_config), ssm_parameter_name);
    // AWSを利用せずに動作確認する場合はコメントアウト
    ssm.load_dotenv().await?;
    let envs = env::Env::new();

    let storage: Arc<dyn Storage> = Arc::new(s3::Adapter::new(
        aws_sdk_s3::Client::new(&aws_config),
        envs.s3_bucket_name.clone(),
    ));
    let mail: Arc<dyn Mail> = Arc::new(infra::ses::Adapter::new(
        aws_sdk_sesv2::Client::new(&aws_config),
        &envs.from_email_address,
    ));
    let error_notifier: Arc<dyn ErrorNotifier> = Arc::new(sentry_adapter::Adapter::new(
        ::sentry::Client::from_config(::sentry::apply_defaults({
            let mut options = ::sentry::ClientOptions::default();
            options.dsn =
                Some(Dsn::from_str(envs.sentry_dsn.as_str()).map_err(Internal.from_srcf())?);
            options.transport = Some(Arc::new(::sentry::transports::DefaultTransportFactory));
            options
        })),
        env::Env::is_local(),
    ));
    adapter::set_global_error_notifier(error_notifier.clone());
    let cognito_client = aws_sdk_cognitoidentityprovider::Client::new(&aws_config);
    let user_auth: Option<Arc<dyn UserAuth>> = match (
        envs.cognito_user_pool_id.clone(),
        envs.cognito_user_client_id.clone(),
    ) {
        (Some(pool_id), Some(client_id)) => {
            if pool_id == envs.cognito_admin_user_pool_id {
                return Err(Internal.with("user and admin Cognito pools must be different"));
            }
            Some(Arc::new(cognito::Adapter::new(
                cognito_client.clone(),
                pool_id,
                Some(client_id),
            )))
        }
        (None, None) => None,
        _ => {
            return Err(
                Internal.with("both COGNITO_USER_POOL_ID and COGNITO_USER_CLIENT_ID must be set")
            );
        }
    };
    let admin_auth: Arc<dyn AdminAuth> = Arc::new(cognito::Adapter::new(
        cognito_client,
        envs.cognito_admin_user_pool_id.clone(),
        envs.cognito_admin_client_id.clone(),
    ));
    let sns_task_queue: Arc<dyn TaskQueue> =
        Arc::new(sns::Adapter::new(aws_sdk_sns::Client::new(&aws_config)));
    let sqs_task_queue: Arc<dyn TaskQueue> =
        Arc::new(sqs::Adapter::new(aws_sdk_sqs::Client::new(&aws_config)));
    let remote_function: Arc<dyn RemoteFunction> = Arc::new(lambda::Adapter::new(
        aws_sdk_lambda::Client::new(&aws_config),
    ));

    let db_session: Arc<dyn DBSession> =
        Arc::new(session_manager::SessionManager::new(&envs.database_url).await?);
    let user_repository: Arc<dyn UserRepository> = Arc::new(repository::user::Repository::new());
    let order_repository: Arc<dyn OrderRepository> = Arc::new(repository::order::Repository::new());
    let order_detail_repository: Arc<dyn OrderDetailRepository> =
        Arc::new(repository::order_detail::Repository::new());

    let image_cdn: Option<Arc<dyn ImageCdn>> =
        if let (Some(domain), Some(key_pair_id), Some(private_key)) = (
            envs.cloudfront_domain.clone(),
            envs.cloudfront_key_pair_id.clone(),
            envs.cloudfront_private_key.clone(),
        ) {
            Some(Arc::new(cloudfront::Adapter::new(
                domain,
                key_pair_id,
                private_key,
            )?))
        } else {
            None
        };

    let app = App {
        env: envs,
        storage,
        mail,
        error_notifier,
        admin_auth,
        sns_task_queue,
        sqs_task_queue,
        remote_function,
        db_session,
        user_repository,
        order_repository,
        order_detail_repository,

        image_cdn,
        user_auth,
    };

    APP.set(app).unwrap();
    Ok(APP.get().unwrap())
}

pub fn init_log() {
    infra::log::init();
}
