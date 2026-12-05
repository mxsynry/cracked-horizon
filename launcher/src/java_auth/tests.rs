use super::*;
use crate::account::MemoryStore;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

#[test]
fn custom_auth_signs_in_and_refreshes_without_saving_password() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/auth", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for n in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            assert!(first.contains(if n == 0 { "/authenticate" } else { "/refresh" }));
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let request: Value = serde_json::from_slice(&body).unwrap();
            let answer = json!({
                "accessToken": if n == 0 { "initial-token" } else { "refreshed-token" },
                "clientToken": request["clientToken"],
                "selectedProfile": {"id": "11111111-2222-3333-4444-555555555555", "name": "Example"}
            })
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                answer.len(), answer
            )
            .unwrap();
            requests.push(request);
        }
        requests
    });
    let store = MemoryStore::default();
    let auth = sign_in(
        "instance:example",
        &base,
        &base,
        "example@example.org",
        "password:123456",
        &store,
    )
    .unwrap();
    assert_eq!(auth.uuid, "11111111222233334444555555555555");
    let saved = store.get(&key("instance:example")).unwrap().unwrap();
    assert!(!saved.contains("password"));
    assert!(!saved.contains("example@example.org"));
    let player = player_with("instance:example", &auth, &store).unwrap();
    assert_eq!(
        (
            player.name.as_str(),
            player.token.as_str(),
            player.user_type
        ),
        ("Example", "refreshed-token", "mojang")
    );
    let requests = server.join().unwrap();
    assert_eq!(requests[0]["password"], "password:123456");
    assert!(requests[1].get("password").is_none());
}

#[test]
fn custom_auth_rejects_plaintext_remote_urls_and_invalid_profiles() {
    assert!(endpoint("http://accounts.example.org/api").is_err());
    assert!(endpoint("https://user:pass@example.org/api").is_err());
    assert!(endpoint("https://accounts.example.org/api?token=secret").is_err());
    assert!(profile(&json!({"selectedProfile": {"id": "not-a-uuid", "name": "Example"}})).is_err());
}
