use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, CONTENT_TYPE};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::error::{ApiError, Rail0Error, Result};
use crate::path::with_query;
use crate::requests::{Page, PageLinks, PageMeta};

/// One log record, emitted per request attempt.
///
/// The bodies are the real ones: a login answer carries the token and a submit the signed
/// transaction. Leave them out of any log you keep.
#[derive(Debug)]
pub struct LogEntry {
    pub method: String,
    pub url: String,
    pub duration: Duration,
    pub request_body: Option<Value>,
    /// HTTP status. `None` when no answer arrived.
    pub status: Option<u16>,
    pub response_body: Option<Value>,
    /// The network error, or the refusal of a non-2xx answer.
    pub error: Option<String>,
    /// 1-based attempt number. Set only when retries are on.
    pub attempt: Option<u32>,
    pub will_retry: bool,
}

/// Called once per request attempt.
pub type Logger = Arc<dyn Fn(LogEntry) + Send + Sync>;

/// A logger that prints one line per attempt to stderr, without the bodies.
pub fn debug_logger() -> Logger {
    Arc::new(|e: LogEntry| {
        let attempt = e.attempt.map(|n| format!(" [attempt {n}]"));
        let status = e.status.map(|s| format!(" {s}"));
        let error = e.error.map(|text| format!(" ! {text}"));
        let retry = if e.will_retry { ", retrying" } else { "" };
        eprintln!(
            "[rail0]{} {}{} {} {}ms{}{retry}",
            attempt.unwrap_or_default(),
            e.method,
            status.unwrap_or_default(),
            e.url,
            e.duration.as_millis(),
            error.unwrap_or_default(),
        );
    })
}

/// Options of [`Rail0Client::new`](crate::Rail0Client::new).
#[derive(Clone)]
pub struct ClientOptions {
    /// The gateway's URL, e.g. `"https://api.rail0.xyz"`.
    pub base_url: String,
    /// Sent with every request.
    pub headers: HashMap<String, String>,
    /// The limit of ONE attempt, the reading of the body included. Default: 30 s.
    pub timeout: Duration,
    /// Extra attempts after a network error or a timeout. READS ONLY: a write may have been carried
    /// out even when no answer came back. Default: 0.
    pub max_retries: u32,
    /// The wait before the first retry. It doubles each time. Default: 200 ms.
    pub retry_delay: Duration,
    /// Wait and repeat a rate-limited request, whatever its method: the gateway refused it before
    /// running anything. Off by default, because the wait holds the caller: read
    /// [`ApiError::retry_after`] instead.
    pub retry_on_429: bool,
    /// The longest `Retry-After` to honor. Default: 60 s.
    pub retry_after_cap: Duration,
    /// Called once per attempt: see [`debug_logger`].
    pub logger: Option<Logger>,
    /// Your own `reqwest::Client`, e.g. for a proxy. By default one that follows no redirects.
    pub client: Option<reqwest::Client>,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            headers: HashMap::new(),
            timeout: Duration::from_secs(30),
            max_retries: 0,
            retry_delay: Duration::from_millis(200),
            retry_on_429: false,
            retry_after_cap: Duration::from_secs(60),
            logger: None,
            client: None,
        }
    }
}

/// How long to wait before retrying a rate-limited request. Same rules as the other rail0 SDKs.
///
/// A wait the server asked for is honored in full (up to `cap`) and the jitter is ADDED: scaling it
/// down would retry inside the window and earn a second 429. The jitter is there because callers
/// sharing one session are told the same time and would wake together.
///
/// Without an instruction (absent or zero: a `Retry-After: 0` taken literally is a burst of
/// requests against the limiter), the wait is the exponential backoff with equal jitter: half fixed,
/// half random, so that it never gets close to zero.
///
/// `attempt` is 1 for the first retry. `jitter` is in [0, 1).
pub fn throttle_delay(
    retry_after: Option<Duration>,
    attempt: u32,
    base: Duration,
    cap: Duration,
    jitter: f64,
) -> Duration {
    match retry_after {
        Some(wait) if !wait.is_zero() => wait.min(cap).saturating_add(base.mul_f64(jitter)),
        _ => {
            let half = backoff(base, attempt).min(cap.saturating_mul(2)) / 2;
            half.saturating_add(half.mul_f64(jitter)).min(cap)
        }
    }
}

fn backoff(base: Duration, attempt: u32) -> Duration {
    base.saturating_mul(2u32.saturating_pow(attempt.saturating_sub(1)))
}

/// A number in [0, 1), from the randomness std seeds its hash maps with.
fn random() -> f64 {
    let bits = RandomState::new().build_hasher().finish();
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

/// The transport shared by every resource.
pub(crate) struct HttpClient {
    options: ClientOptions,
    client: reqwest::Client,
    headers: RwLock<HashMap<String, String>>,
}

impl HttpClient {
    pub fn new(options: ClientOptions) -> Self {
        let client = options.client.clone().unwrap_or_else(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("the TLS backend could not be initialized")
        });
        Self {
            client,
            headers: RwLock::new(options.headers.clone()),
            options: ClientOptions {
                base_url: options.base_url.trim_end_matches('/').to_owned(),
                ..options
            },
        }
    }

    /// Sets the Bearer token of every later request, or clears it.
    pub fn set_auth_token(&self, token: Option<&str>) {
        let mut headers = self.headers.write().unwrap_or_else(PoisonError::into_inner);
        headers.retain(|name, _| !name.eq_ignore_ascii_case("authorization"));
        if let Some(token) = token {
            headers.insert("Authorization".into(), format!("Bearer {token}"));
        }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.call(Method::GET, path, None, None).await
    }

    pub async fn post<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        let body = serde_json::to_value(body)?;
        self.call(Method::POST, path, Some(body), None).await
    }

    pub async fn patch<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        let body = serde_json::to_value(body)?;
        self.call(Method::PATCH, path, Some(body), None).await
    }

    /// A request whose body, if any, is already JSON.
    pub async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        idempotency_key: Option<&str>,
    ) -> Result<T> {
        let (value, _) = self.send(method, path, body, idempotency_key).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// A request whose answer says nothing beyond its success.
    pub async fn run(&self, method: Method, path: &str, body: Option<Value>) -> Result<()> {
        self.send(method, path, body, None).await.map(|_| ())
    }

    /// GETs a list. The gateway answers a bare JSON array and pages in its headers.
    pub async fn list<T: DeserializeOwned>(
        &self,
        route: impl Into<String>,
        filters: &impl Serialize,
    ) -> Result<Page<T>> {
        let path = with_query(route, filters)?;
        let (value, headers) = self.send(Method::GET, &path, None, None).await?;
        let data: Vec<T> = serde_json::from_value(value)?;
        let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
        let number = |name: &str, fallback: u64| {
            text(name)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(fallback)
        };
        let links = parse_links(text("link").unwrap_or_default());
        let meta = PageMeta {
            page: number("x-page", 1),
            per_page: number("x-per-page", data.len() as u64),
            total: number("x-total-count", data.len() as u64),
            total_pages: number("x-total-pages", 1),
            next_cursor: text("x-next-cursor")
                .filter(|cursor| !cursor.is_empty())
                .map(str::to_owned)
                .or_else(|| cursor_of(links.next.as_deref()?)),
            links,
        };
        Ok(Page { data, meta })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        idempotency_key: Option<&str>,
    ) -> Result<(Value, HeaderMap)> {
        let options = &self.options;
        let url = format!("{}{path}", options.base_url);
        // retry_on_429 allows one retry on its own: needing max_retries as well would make the
        // flag a silent no-op.
        let budget = options.max_retries.max(u32::from(options.retry_on_429));
        let mut attempt = 0;
        loop {
            attempt += 1;
            let start = Instant::now();
            let exchange = self
                .exchange(&method, &url, body.as_ref(), idempotency_key)
                .await;

            let left = attempt <= budget;
            let wait = match &exchange.result {
                // The one status to retry, whatever the method: the gateway refuses it before the
                // request reaches the application, so nothing ran and nothing can run twice.
                Err(Rail0Error::Api(err)) if err.status == 429 && options.retry_on_429 && left => {
                    Some(throttle_delay(
                        err.retry_after,
                        attempt,
                        options.retry_delay,
                        options.retry_after_cap,
                        random(),
                    ))
                }
                // Only a read is asked again. A write that got no answer may have been carried out
                // all the same, and repeating it can do the work twice.
                Err(err) if method == Method::GET && left && is_network(err) => {
                    Some(backoff(options.retry_delay, attempt))
                }
                _ => None,
            };

            if let Some(logger) = &options.logger {
                logger(LogEntry {
                    method: method.to_string(),
                    url: url.clone(),
                    duration: start.elapsed(),
                    request_body: body.clone(),
                    status: exchange.status.map(|s| s.as_u16()),
                    response_body: exchange.body.clone(),
                    error: exchange.result.as_ref().err().map(ToString::to_string),
                    attempt: (budget > 0).then_some(attempt),
                    will_retry: wait.is_some(),
                });
            }
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => {
                    let headers = exchange.result?;
                    return Ok((exchange.body.unwrap_or_default(), headers));
                }
            }
        }
    }

    /// One attempt. The timeout covers the body too.
    async fn exchange(
        &self,
        method: &Method,
        url: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Exchange {
        let mut request = self
            .client
            .request(method.clone(), url)
            .timeout(self.options.timeout);
        {
            let headers = self.headers.read().unwrap_or_else(PoisonError::into_inner);
            for (name, value) in headers.iter() {
                request = request.header(name, value);
            }
        }
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }

        let response = match request.send().await {
            Ok(response) => response,
            Err(err) => return Exchange::failed(None, err.into()),
        };
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.bytes().await;

        if !status.is_success() {
            // An error status keeps its meaning even when its body is lost.
            let body = bytes.ok().and_then(|b| serde_json::from_slice(&b).ok());
            let error = api_error(status, &headers, body.as_ref());
            return Exchange {
                status: Some(status),
                body,
                result: Err(Rail0Error::Api(error)),
            };
        }
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(err) => return Exchange::failed(Some(status), err.into()),
        };
        if bytes.is_empty() {
            // Only a 204 has nothing to say. Any other success carries JSON, and answering nothing
            // would read as "done" on a submit and as "no results" on a list.
            let result = match status {
                StatusCode::NO_CONTENT => Ok(headers),
                _ => Err(Rail0Error::LostBody {
                    status: status.as_u16(),
                }),
            };
            return Exchange {
                status: Some(status),
                body: None,
                result,
            };
        }
        match serde_json::from_slice(&bytes) {
            Ok(body) => Exchange {
                status: Some(status),
                body: Some(body),
                result: Ok(headers),
            },
            Err(err) => Exchange::failed(Some(status), err.into()),
        }
    }
}

struct Exchange {
    status: Option<StatusCode>,
    body: Option<Value>,
    result: Result<HeaderMap>,
}

impl Exchange {
    fn failed(status: Option<StatusCode>, error: Rail0Error) -> Self {
        Self {
            status,
            body: None,
            result: Err(error),
        }
    }
}

fn is_network(err: &Rail0Error) -> bool {
    match err {
        Rail0Error::Http(err) => !err.is_builder() && !err.is_redirect(),
        Rail0Error::LostBody { .. } => true,
        _ => false,
    }
}

/// The gateway's `{code, title, detail}`, or the same shape for a proxy's HTML page.
fn api_error(status: StatusCode, headers: &HeaderMap, body: Option<&Value>) -> ApiError {
    let field = |name: &str| {
        let text = body?.get(name)?.as_str()?;
        Some(text.to_owned())
    };
    let known = field("code");
    ApiError {
        status: status.as_u16(),
        title: known.as_ref().and_then(|_| field("title")),
        detail: known.as_ref().and_then(|_| field("detail")),
        code: known.unwrap_or_else(|| "unknown_error".into()),
        // In seconds. The gateway never sends the date form.
        retry_after: headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok()?.trim().parse().ok())
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()),
    }
}

/// RFC 8288 `Link`. The URIs are relative to the requested URL, and may contain commas.
fn parse_links(raw: &str) -> PageLinks {
    let mut links = PageLinks::default();
    for part in raw.split('<').skip(1) {
        let Some((uri, params)) = part.split_once('>') else {
            continue;
        };
        let rel = params.split("rel=").nth(1).unwrap_or_default();
        let slot = match rel.trim_matches(|c: char| !c.is_ascii_alphabetic()) {
            "first" => &mut links.first,
            "prev" => &mut links.prev,
            "next" => &mut links.next,
            "last" => &mut links.last,
            _ => continue,
        };
        *slot = Some(uri.to_owned());
    }
    links
}

/// The `after` of a `next` link. None for a page-number link, which has none.
fn cursor_of(uri: &str) -> Option<String> {
    let (_, query) = uri.split_once('?')?;
    let raw = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("after="))?;
    let decoded = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .ok()?;
    (!decoded.is_empty()).then(|| decoded.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_delays() {
        let secs = Duration::from_secs_f64;
        let delay = |retry_after: Option<f64>, attempt, jitter| {
            let wait = throttle_delay(
                retry_after.map(secs),
                attempt,
                secs(1.0),
                secs(60.0),
                jitter,
            );
            wait.as_secs_f64()
        };
        assert_eq!(delay(Some(10.0), 1, 0.5), 10.5);
        assert_eq!(delay(Some(600.0), 1, 0.5), 60.5);
        assert_eq!(delay(Some(0.0), 1, 0.5), 0.75);
        assert_eq!(delay(None, 1, 0.5), 0.75);
        assert_eq!(delay(None, 3, 0.0), 2.0);
        assert_eq!(delay(None, 20, 0.5), 60.0);
        assert_eq!(delay(None, 9999, 0.5), 60.0);
        assert!((0..1000).all(|_| (0.0..1.0).contains(&random())));
    }

    #[test]
    fn links() {
        let links = parse_links(
            r#"</p?status=a,b&page=1>; rel="prev", </p?status=a,b&after=c%2F2>; rel="next""#,
        );
        assert_eq!(links.prev.as_deref(), Some("/p?status=a,b&page=1"));
        assert_eq!(cursor_of(&links.next.unwrap()).as_deref(), Some("c/2"));
        assert_eq!(cursor_of("/p?page=2"), None);
        assert_eq!(parse_links(""), PageLinks::default());
    }
}
