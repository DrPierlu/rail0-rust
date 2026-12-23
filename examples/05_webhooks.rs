//! A webhook endpoint that checks the signature, on the standard library alone.
//!
//!     RAIL0_WEBHOOK_SECRET=... cargo run --example 05_webhooks
//!
//! The secret is the `shared_secret` that `webhooks.create` returned. In a real service use your
//! web framework: what matters is to verify the RAW body, before parsing it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use rail0::*;

fn handle(mut stream: TcpStream, secret: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut headers = Vec::new();
    for line in reader.by_ref().lines().skip(1) {
        match line?.split_once(':') {
            Some((name, value)) => headers.push((name.to_lowercase(), value.trim().to_owned())),
            None => break, // the blank line before the body
        }
    }
    let header = |name: &str| {
        let found = headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_str())
    };
    let length = header("content-length").and_then(|v| v.parse().ok());
    let mut body = Vec::new();
    reader.take(length.unwrap_or(0)).read_to_end(&mut body)?;

    // After a rotation the second header is signed with the old secret, so deliveries keep
    // verifying here until the new one is deployed.
    let timestamp = header(WEBHOOK_TIMESTAMP_HEADER);
    let valid = [WEBHOOK_SIGNATURE_HEADER, WEBHOOK_SIGNATURE_PREVIOUS_HEADER]
        .iter()
        .any(|name| verify_webhook_signature(&body, header(name), timestamp, secret));
    if valid {
        // An event can arrive twice: its id is the key to recognize it.
        match serde_json::from_slice::<Event>(&body) {
            Ok(event) => println!("{} {}", event.id, event.topic),
            Err(err) => eprintln!("not an event: {err}"),
        }
    }
    let status = if valid {
        "204 No Content"
    } else {
        "401 Unauthorized"
    };
    write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\n\r\n")
}

fn main() -> std::io::Result<()> {
    let secret = std::env::var("RAIL0_WEBHOOK_SECRET").expect("set RAIL0_WEBHOOK_SECRET");
    for stream in TcpListener::bind("127.0.0.1:8000")?.incoming() {
        if let Err(err) = handle(stream?, &secret) {
            eprintln!("{err}");
        }
    }
    Ok(())
}
