use actix_web::{
    http::{Method, StatusCode, header},
    test,
};
use serde_json::{Value, json};

const USER_API: &str = "/api/graphql";
const ADMIN_API: &str = "/api/admin/graphql";
const ALICE: Option<&str> = Some("alice-token");
const BOB: Option<&str> = Some("bob-token");
const CREATE_USER: &str = r#"mutation { userCreate(input: {name: "Alice", birthdate: "1990-01-01", gender: FEMALE}) { item { id name } } }"#;
const UPDATE_USER: &str = r#"mutation { userUpdate(input: {name: "Alicia", birthdate: "1990-01-01", gender: FEMALE}) { item { id name } } }"#;
const CREATE_ORDER: &str = r#"mutation($details: [OrderDetailCreateInput!]!) { orderCreate(input: {details: $details}) { item { id details { productName quantity } } } }"#;
const ORDER: &str = "query($id: ID!) { order(id: $id) { item { id user { id } details { productName quantity } } } }";

async fn client() -> (
    app::App,
    impl AsyncFn(&'static str, Option<&'static str>, &'static str, Value) -> Value,
) {
    let app = app::test_support::application().await;
    let application = api::Application::new(app.clone()).await;
    let service = test::init_service(application.build()).await;
    let send = async move |path, token, query, variables| {
        let mut request = test::TestRequest::post().uri(path).set_json(json!({
            "query": query,
            "variables": variables,
        }));
        if let Some(token) = token {
            request = request.insert_header((header::AUTHORIZATION, format!("Bearer {token}")));
        }
        let response = test::call_service(&service, request.to_request()).await;
        assert_eq!(response.status(), StatusCode::OK);
        test::read_body_json(response).await
    };
    (app, send)
}

fn data(reply: &Value) -> &Value {
    assert!(reply.get("errors").is_none(), "{reply}");
    &reply["data"]
}

fn assert_error(reply: &Value, code: &str) {
    assert_eq!(reply["errors"][0]["extensions"]["code"], code, "{reply}");
}

#[actix_web::test]
async fn public_health_and_separate_user_and_admin_authentication() {
    let (_, send) = client().await;
    assert_eq!(
        data(&send(USER_API, None, "{ health }", json!({})).await)["health"],
        "ok"
    );
    for token in [None, Some("invalid-token"), Some("admin-token")] {
        let reply = send(USER_API, token, "{ me { item { id } } }", json!({})).await;
        assert_error(&reply, "UNAUTHORIZED");
    }
    for token in [None, ALICE] {
        assert_error(
            &send(ADMIN_API, token, "{ me }", json!({})).await,
            "UNAUTHORIZED",
        );
    }
    assert_eq!(
        data(&send(ADMIN_API, Some("admin-token"), "{ me }", json!({})).await)["me"],
        "operator"
    );
}

#[actix_web::test]
async fn only_the_owner_can_presign_an_asset() {
    let (_, send) = client().await;
    let query =
        "query($key: String!, $size: ImageSize) { preSignDownload(key: $key, size: $size) }";
    let owned = send(
        USER_API,
        ALICE,
        query,
        json!({"key":"asset/alice/avatar.png", "size":"MEDIUM"}),
    )
    .await;
    assert_eq!(
        data(&owned)["preSignDownload"],
        "https://storage.example.test/download"
    );
    for key in [
        "asset/bob/avatar.png",
        "asset/alice/../avatar.png",
        "asset/alice/%2e%2e/avatar.png",
    ] {
        assert_error(
            &send(USER_API, ALICE, query, json!({"key": key})).await,
            "FORBIDDEN",
        );
    }
}

#[actix_web::test]
async fn mutations_persist_and_a_late_failure_rolls_back_the_order() {
    let (app, send) = client().await;
    assert_eq!(
        data(&send(USER_API, ALICE, CREATE_USER, json!({})).await)["userCreate"]["item"]["id"],
        "alice"
    );
    assert_error(
        &send(USER_API, ALICE, CREATE_USER, json!({})).await,
        "DUPLICATED",
    );
    assert_eq!(
        data(&send(USER_API, ALICE, UPDATE_USER, json!({})).await)["userUpdate"]["item"]["name"],
        "Alicia"
    );

    let created = send(
        USER_API,
        ALICE,
        CREATE_ORDER,
        json!({"details": [{"name": "Tea", "quantity": 2}]}),
    )
    .await;
    let order = &data(&created)["orderCreate"]["item"];
    let order_id = order["id"].as_str().unwrap();
    assert_eq!(
        order["details"],
        json!([{"productName":"Tea", "quantity":2}])
    );
    let found = send(USER_API, ALICE, ORDER, json!({"id": order_id})).await;
    assert_eq!(data(&found)["order"]["item"]["user"]["id"], "alice");
    assert_eq!(data(&found)["order"]["item"]["details"], order["details"]);
    assert_error(
        &send(USER_API, BOB, ORDER, json!({"id": order_id})).await,
        "BAD_REQUEST",
    );

    let invalid = send(
        USER_API,
        ALICE,
        CREATE_ORDER,
        json!({"details": [{"name": "", "quantity": 1}]}),
    )
    .await;
    assert_error(&invalid, "BAD_REQUEST");
    let failed = send(
        USER_API,
        ALICE,
        CREATE_ORDER,
        json!({"details": [
            {"name":"written before the failure", "quantity":1},
            {"name":"rejected test item", "quantity":1}
        ]}),
    )
    .await;
    assert_error(&failed, "INTERNAL");
    let me = send(
        USER_API,
        ALICE,
        "{ me { item { name gender { value label } orders { id } } } }",
        json!({}),
    )
    .await;
    assert_eq!(
        data(&me)["me"]["item"],
        json!({
            "name":"Alicia",
            "gender":{"value":"FEMALE", "label":"女性"},
            "orders":[{"id":order_id}],
        })
    );
    assert_eq!(app::test_support::stored_detail_names(&app).await, ["Tea"]);

    let delete = send(
        USER_API,
        ALICE,
        "mutation { userDelete { isOk } }",
        json!({}),
    )
    .await;
    assert_eq!(
        delete["errors"][0]["path"],
        json!(["userDelete"]),
        "{delete}"
    );
    assert!(
        matches!(
            delete["errors"][0]["extensions"]["code"].as_str(),
            Some("FORBIDDEN" | "INTERNAL")
        ),
        "{delete}"
    );
    let found = send(USER_API, ALICE, ORDER, json!({"id": order_id})).await;
    assert_eq!(data(&found)["order"]["item"]["id"], order_id);
}

#[actix_web::test]
async fn request_size_origins_and_debug_headers_are_enforced() {
    let application = api::Application::new(app::test_support::application().await).await;
    let service = test::init_service(application.build()).await;
    for (origin, allowed) in [
        ("https://app.example.test", true),
        ("https://other.example.test", false),
    ] {
        let request = test::TestRequest::default()
            .method(Method::OPTIONS)
            .uri(USER_API)
            .insert_header((header::ORIGIN, origin))
            .insert_header((header::ACCESS_CONTROL_REQUEST_METHOD, "POST"));
        let response = test::call_service(&service, request.to_request()).await;
        assert_eq!(
            response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            allowed
        );
    }
    let too_large = test::TestRequest::post()
        .uri(USER_API)
        .set_json(json!({"query": "{ health }", "variables": {"padding": "x".repeat(256 * 1024)}}));
    assert_eq!(
        test::call_service(&service, too_large.to_request())
            .await
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let debug = test::TestRequest::post()
        .uri(USER_API)
        .peer_addr("127.0.0.1:12345".parse().unwrap())
        .insert_header((header::HOST, "localhost"))
        .insert_header(("x-debug-user-id", "alice"))
        .set_json(json!({"query":"{ me { item { id } } }"}));
    let reply: Value = test::call_and_read_body_json(&service, debug.to_request()).await;
    assert_error(&reply, "UNAUTHORIZED");
}
