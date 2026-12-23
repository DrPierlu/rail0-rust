mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{client, options};
use rail0::*;

const LIMITED: &str = r#"{"code": "rate_limited", "title": "Too many", "detail": "Slow down"}"#;

// ── Errors ───────────────────────────────────────────────────────────

#[tokio::test]
async fn api_error() {
    let mut server = mockito::Server::new_async().await;
    let route = server.mock("GET", "/health").with_status(429);
    route
        .with_header("Retry-After", "7")
        .with_body(LIMITED)
        .create_async()
        .await;
    let error = client(&server.url()).health.get().await.unwrap_err();
    assert_eq!(error.to_string(), "rate_limited (HTTP 429): Slow down");
    let api = error.api().unwrap();
    assert_eq!((api.status, api.title.as_deref()), (429, Some("Too many")));
    assert_eq!(api.retry_after, Some(Duration::from_secs(7)));
    assert!(api.hint().is_some());
}

#[tokio::test]
async fn an_answer_that_is_not_the_gateways() {
    let mut server = mockito::Server::new_async().await;
    let route = server.mock("GET", "/health").with_status(502);
    route.with_body("<h1>Bad gateway</h1>").create_async().await;
    let error = client(&server.url()).health.get().await.unwrap_err();
    assert_eq!(error.to_string(), "unknown_error (HTTP 502)");
    assert_eq!(error.api().unwrap().hint(), None);
}

// ── Lists ────────────────────────────────────────────────────────────

#[tokio::test]
async fn pagination() {
    let mut server = mockito::Server::new_async().await;
    server
        .mock("GET", "/payments?page=2")
        .with_header("x-page", "2")
        .with_header("x-per-page", "1")
        .with_header("x-total-count", "3")
        .with_header("x-total-pages", "3")
        .with_header(
            "Link",
            r#"</payments?page=1>; rel="prev", </payments?page=3>; rel="next""#,
        )
        .with_body(r#"[{"id": "a"}]"#)
        .create_async()
        .await;
    let filters = PaymentFilters {
        page: Some(2),
        ..Default::default()
    };
    let page = client(&server.url()).payments.list(&filters).await.unwrap();
    assert_eq!(page.data[0].id, "a");
    let want = PageMeta {
        page: 2,
        per_page: 1,
        total: 3,
        total_pages: 3,
        links: PageLinks {
            prev: Some("/payments?page=1".into()),
            next: Some("/payments?page=3".into()),
            ..Default::default()
        },
        next_cursor: None,
    };
    assert_eq!(page.meta, want);
}

#[tokio::test]
async fn cursor() {
    for (header, value, want) in [
        ("x-next-cursor", "c1", Some("c1")),
        ("Link", r#"</events?after=c%2F2>; rel="next""#, Some("c/2")),
        ("x-page", "1", None),
    ] {
        let mut server = mockito::Server::new_async().await;
        let route = server.mock("GET", "/events").with_header(header, value);
        route.with_body("[]").create_async().await;
        let events = client(&server.url()).events;
        let page = events.list(&Default::default()).await.unwrap();
        assert_eq!(page.meta.next_cursor.as_deref(), want);
    }
}

// ── Headers ──────────────────────────────────────────────────────────

#[tokio::test]
async fn token_replaces_the_callers_own_header() {
    let mut server = mockito::Server::new_async().await;
    let authorizations = |request: &mockito::Request| request.header("authorization").len();
    let with = server
        .mock("GET", "/tokens")
        .match_header("authorization", "Bearer new")
        .match_header("x-a", "1")
        .match_request(move |r| authorizations(r) == 1)
        .with_body("[]")
        .create_async()
        .await;
    let c = Rail0Client::new(ClientOptions {
        headers: [("authorization", "Bearer old"), ("X-A", "1")]
            .map(|(k, v)| (k.into(), v.into()))
            .into(),
        ..options(&format!("{}/", server.url()))
    });
    c.set_auth_token(Some("new"));
    c.tokens.list(&Default::default()).await.unwrap();
    with.assert_async().await;
    with.remove_async().await;

    let without = server
        .mock("GET", "/tokens")
        .match_request(move |r| authorizations(r) == 0)
        .with_body("[]")
        .create_async()
        .await;
    c.set_auth_token(None);
    c.tokens.list(&Default::default()).await.unwrap();
    without.assert_async().await;
}

// ── Retries, and bodies that never arrive ────────────────────────────
// On a real socket: what matters here happens between the headers and the body.

const HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n";

/// Answers each connection with `answer(its number, stream)`. Returns the URL and the count.
fn serve(answer: impl Fn(usize, &mut TcpStream) + Send + 'static) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    std::thread::spawn(move || {
        let mut open = Vec::new(); // a stalled answer keeps its connection
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 65536]);
            answer(counter.fetch_add(1, Ordering::SeqCst) + 1, &mut stream);
            open.push(stream);
        }
    });
    (url, hits)
}

fn send(stream: &mut TcpStream, text: &str) {
    let _ = stream.write_all(text.as_bytes());
}

fn ok(stream: &mut TcpStream, body: &str) {
    send(
        stream,
        &format!("{HEAD}Content-Length: {}\r\n\r\n{body}", body.len()),
    );
}

fn limited(stream: &mut TcpStream) {
    let length = LIMITED.len();
    let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0.01\r\nConnection: close\r\n";
    send(
        stream,
        &format!("{head}Content-Length: {length}\r\n\r\n{LIMITED}"),
    );
}

fn cut(stream: &mut TcpStream) {
    send(stream, &format!("{HEAD}Content-Length: 50\r\n\r\n"));
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

fn fast(url: &str, max_retries: u32) -> ClientOptions {
    ClientOptions {
        timeout: Duration::from_millis(300),
        max_retries,
        retry_delay: Duration::from_millis(1),
        ..options(url)
    }
}

#[tokio::test]
async fn a_read_is_retried_on_a_network_error() {
    let (url, hits) = serve(|n, s| if n < 3 { cut(s) } else { ok(s, "[]") });
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let c = Rail0Client::new(ClientOptions {
        logger: Some(Arc::new(move |e: LogEntry| log.lock().unwrap().push(e))),
        ..fast(&url, 2)
    });
    c.tokens.list(&Default::default()).await.unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 3);

    let (url, hits) = serve(|_, s| cut(s));
    let error = Rail0Client::new(fast(&url, 2))
        .health
        .get()
        .await
        .unwrap_err();
    assert!(matches!(error, Rail0Error::Http(_)), "{error}");
    assert_eq!(hits.load(Ordering::SeqCst), 3);

    let seen = seen.lock().unwrap();
    let attempts: Vec<_> = seen.iter().map(|e| (e.attempt, e.will_retry)).collect();
    assert_eq!(
        attempts,
        [(Some(1), true), (Some(2), true), (Some(3), false)]
    );
    assert!(seen[0].error.is_some() && seen[0].response_body.is_none());
    assert_eq!(seen[2].response_body, Some(serde_json::json!([])));
    assert_eq!(
        (seen[2].method.as_str(), seen[2].status),
        ("GET", Some(200))
    );
}

#[tokio::test]
async fn a_write_that_lost_its_answer_is_an_error_and_is_not_repeated() {
    let stall = |_, s: &mut TcpStream| send(s, &format!("{HEAD}Content-Length: 50\r\n\r\n"));
    let trickle = |_, s: &mut TcpStream| {
        send(s, &format!("{HEAD}Content-Length: 5000\r\n\r\n"));
        for _ in 0..100 {
            send(s, " ");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    let empty = |_, s: &mut TcpStream| ok(s, "");
    for (name, (url, hits)) in [
        ("stall", serve(stall)),
        ("trickle", serve(trickle)),
        ("cut", serve(|_, s| cut(s))),
        ("empty", serve(empty)),
    ] {
        let start = Instant::now();
        let c = Rail0Client::new(ClientOptions {
            retry_on_429: true,
            ..fast(&url, 3)
        });
        let error = c.payouts.submit("p", "0x").await.unwrap_err();
        let lost = matches!(
            error,
            Rail0Error::Http(_) | Rail0Error::LostBody { status: 200 }
        );
        assert!(lost, "{name}: {error}");
        assert_eq!(hits.load(Ordering::SeqCst), 1, "{name}");
        assert!(start.elapsed() < Duration::from_millis(1500), "{name}");
    }
}

#[tokio::test]
async fn an_http_error_is_not_retried_and_keeps_its_status() {
    // Its body stalls, too.
    let (url, hits) = serve(|_, s| {
        send(s, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 50\r\n\r\n");
    });
    let error = Rail0Client::new(fast(&url, 3))
        .health
        .get()
        .await
        .unwrap_err();
    assert_eq!(error.api().unwrap().status, 502);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_429_is_retried_only_when_asked() {
    let (url, hits) = serve(|n, s| match n {
        1 | 2 => limited(s),
        _ => ok(s, r#"{"nonce": "n", "expires_at": "x"}"#),
    });
    let error = Rail0Client::new(fast(&url, 3)).auth.get_nonce().await;
    assert_eq!(error.unwrap_err().code(), Some("rate_limited"));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    // On its own, without max_retries, the flag allows one retry. A POST too: nothing ran.
    let c = Rail0Client::new(ClientOptions {
        retry_on_429: true,
        ..fast(&url, 0)
    });
    assert_eq!(c.auth.get_nonce().await.unwrap().nonce, "n");
    assert_eq!(hits.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_204_has_no_body() {
    let mut server = mockito::Server::new_async().await;
    let route = server.mock("DELETE", "/webhooks/w").with_status(204);
    route.create_async().await;
    client(&server.url()).webhooks.delete("w").await.unwrap();
}
