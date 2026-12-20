mod common;

use std::time::{Duration, Instant};

use bopfin_server::server::HEADER_READ_TIMEOUT;
use common::Server;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

/// Reads until the server closes the connection, and returns what it sent.
async fn until_closed(stream: &mut TcpStream) -> Vec<u8> {
    let mut received = Vec::new();
    let read = stream.read_to_end(&mut received);
    match tokio::time::timeout(HEADER_READ_TIMEOUT + Duration::from_secs(5), read).await {
        Ok(_) => received,
        Err(_) => panic!("the connection was not closed"),
    }
}

#[tokio::test]
async fn clients_that_never_finish_their_headers_are_cut_off() {
    let s = Server::bare().await;
    let address = s.url.strip_prefix("http://").unwrap();
    let mut slow = TcpStream::connect(address).await.unwrap();
    let started = Instant::now();
    slow.write_all(b"GET /api/v1/system/status HTTP/1.1\r\nHost: x\r\nX-Slow: a").await.unwrap();
    // Further bytes, trickling in, do not extend the deadline.
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        slow.write_all(b"a").await.unwrap();
    }
    until_closed(&mut slow).await;
    let elapsed = started.elapsed();
    assert!(elapsed >= HEADER_READ_TIMEOUT - Duration::from_millis(500), "{elapsed:?}");

    // Everybody else is served as usual meanwhile and afterwards.
    let mut quick = TcpStream::connect(address).await.unwrap();
    quick.write_all(b"GET /api/v1/system/status HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
    let response = until_closed(&mut quick).await;
    assert!(response.starts_with(b"HTTP/1.1 200 OK"), "{}", String::from_utf8_lossy(&response));
}

#[tokio::test]
async fn shutdown_does_not_wait_for_idle_connections() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let config =
        <bopfin_server::state::Config as clap::Parser>::parse_from(["bopfin", "--data-dir", data.to_str().unwrap()]);
    let app = bopfin_server::state::AppState::new(config).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let stop = tokio_util::sync::CancellationToken::new();
    let server = tokio::spawn(bopfin_server::server::serve(app, listener, stop.clone().cancelled_owned()));

    // A keep-alive connection that sits idle after its first request.
    let mut idle = TcpStream::connect(address).await.unwrap();
    idle.write_all(b"GET /api/v1/system/status HTTP/1.1\r\nHost: x\r\n\r\n").await.unwrap();
    let mut buffer = [0; 1024];
    assert!(idle.read(&mut buffer).await.unwrap() > 0);

    let started = Instant::now();
    stop.cancel();
    tokio::time::timeout(Duration::from_secs(10), server).await.expect("the server stopped").unwrap().unwrap();
    assert!(started.elapsed() < Duration::from_secs(6), "{:?}", started.elapsed());
    // No new connections are accepted.
    assert!(TcpStream::connect(address).await.is_err());
}
