use super::debug_user_id;
use actix_web::{http::header, test::TestRequest};
use app::errors::Kind;

#[test]
fn debug_identity_requires_local_mode_peer_host_and_a_value() {
    let loopback = "127.0.0.1:4000".parse().unwrap();
    let remote = "192.0.2.1:4000".parse().unwrap();
    for (local, peer, host, id, permitted) in [
        (true, loopback, "localhost:8080", "alice", true),
        (true, loopback, "127.0.0.1", "alice", true),
        (false, loopback, "localhost", "alice", false),
        (true, remote, "localhost", "alice", false),
        (true, loopback, "localhost.example.test", "alice", false),
        (true, loopback, "localhost", "", false),
    ] {
        let request = TestRequest::default()
            .peer_addr(peer)
            .insert_header((header::HOST, host))
            .insert_header(("x-debug-user-id", id))
            .to_http_request();
        let result = debug_user_id::<String>(&request, local);
        if permitted {
            assert_eq!(result.unwrap(), id);
        } else {
            assert_eq!(result.unwrap_err().kind, Kind::Unauthorized);
        }
    }
}
