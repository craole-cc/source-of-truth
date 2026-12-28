//! Hosts the desktop browser session on its own loopback address.

use {
  crate::__internal::prelude::*,
  axum::routing::post,
  tokio::{
    io::{
      AsyncReadExt,
      AsyncWriteExt,
    },
    net::TcpStream,
  },
};

const COOKIE: &str = configuration::SESSION_COOKIE;
const BOOTSTRAP: &str = "/_open/";
const ISSUE_BOOTSTRAP: &str = "/_open/issue";

struct Bootstrap {
  token: String,
  expires: Instant,
}

/// Credentials for the browser opened by the local application process.
#[derive(Clone)]
pub struct Credentials {
  address: Ipv4Addr,
  bootstrap: Arc<Mutex<Option<Bootstrap>>>,
  session: String,
  opened: Arc<Notify>,
}

impl Credentials {
  /// Generate independent credentials for bootstrap and the browser session.
  ///
  /// # Errors
  /// Returns an error if the OS cannot supply random bytes.
  pub fn new() -> StdResult<Self, Error> {
    let mut host = [0; 3];
    getrandom(&mut host).map_err(|source| Error::RandomGeneration { source })?;
    // Cookies are scoped by host rather than port. Keep the private session on
    // its own loopback host, outside the ordinary 127.0.0.* addresses.
    let address = Ipv4Addr::new(127, 64 | (host[0] & 63), host[1], host[2]);
    Self::resume(address, random_token()?)
  }

  /// Create a container-private browser session on an explicitly selected loopback address.
  ///
  /// # Errors
  /// Returns an error if random credentials cannot be generated.
  pub fn fixed(address: Ipv4Addr) -> StdResult<Self, Error> {
    if address != Ipv4Addr::LOCALHOST {
      return Err(Error::InvalidPrivateSession);
    }
    Self::resume(address, random_token()?)
  }

  /// Reuse a private host and cookie with a fresh one-use browser bootstrap.
  ///
  /// # Errors
  /// Returns an error if the stored credentials are invalid or random bytes are unavailable.
  pub fn resume(address: Ipv4Addr, session: String) -> StdResult<Self, Error> {
    if !matches!(address.octets(), [127, 64..=127, _, _] | [127, 0, 0, 1])
      || session.len() != 64
      || !session.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
      return Err(Error::InvalidPrivateSession);
    }
    Ok(Self {
      address,
      bootstrap: Arc::new(Mutex::new(Some(Bootstrap {
        token: random_token()?,
        expires: Instant::now() + Duration::from_secs(90),
      }))),
      session,
      opened: Arc::new(Notify::new()),
    })
  }

  /// Cookie value for the owner-only browser session record.
  #[must_use]
  pub fn session_token(&self) -> &str {
    &self.session
  }

  /// Wait for the browser to redeem its one-use launch URL.
  pub async fn browser_opened(&self) {
    self.opened.notified().await;
  }

  /// Dedicated loopback address for this launch.
  #[must_use]
  pub const fn address(&self) -> Ipv4Addr {
    self.address
  }

  /// URL for the owner-only desktop launch file.
  #[must_use]
  pub fn open_url(&self, address: SocketAddr) -> Option<String> {
    if address.ip() != self.address {
      return None;
    }
    let guard = self.bootstrap.lock().ok()?;
    let bootstrap = guard.as_ref()?;
    let url = (Instant::now() < bootstrap.expires).then(|| format!("http://{address}{BOOTSTRAP}{}", bootstrap.token));
    drop(guard);
    url
  }

  fn issue_open_url(&self, address: SocketAddr, presented_session: &str) -> StdResult<Option<String>, Error> {
    if address.ip() != self.address || !equal_token(&self.session, presented_session) {
      return Ok(None);
    }
    let token = random_token()?;
    let url = format!("http://{address}{BOOTSTRAP}{token}");
    let mut bootstrap = self.bootstrap.lock().map_err(|poisoned| {
      // The poison error owns a guard that may expose the private bootstrap token in diagnostics.
      drop(poisoned.into_inner());
      Error::LockPoisoned
    })?;
    *bootstrap = Some(Bootstrap {
      token,
      expires: Instant::now() + Duration::from_secs(90),
    });
    drop(bootstrap);
    Ok(Some(url))
  }

  fn redeem(&self, token: &str) -> bool {
    let Ok(mut bootstrap) = self.bootstrap.lock() else {
      return false;
    };
    if bootstrap
      .as_ref()
      .is_some_and(|expected| Instant::now() < expected.expires && equal_token(&expected.token, token))
    {
      bootstrap.take();
      self.opened.notify_one();
      return true;
    }
    false
  }
}

#[derive(Clone)]
struct Access {
  address: SocketAddr,
  host: String,
  origin: String,
  credentials: Credentials,
}

/// Run the local application with a browser session independent of the public router.
///
/// # Errors
/// Returns an error if the listener is on the wrong address or serving fails.
pub async fn serve_on(
  listener: TcpListener,
  notes_url: Option<String>,
  vault: Arc<dyn VaultSearch>,
  store: Guarded<dyn Store>,
  credentials: Credentials,
  config: Option<PathBuf>,
) -> Result<()> {
  serve_on_dynamic(
    listener,
    Arc::new(Mutex::new(notes_url)),
    vault,
    store,
    credentials,
    config,
  )
  .await
}

/// Run the local application with a dynamically updated notes URL.
///
/// # Errors
/// Returns an error if the listener is on the wrong address or serving fails.
pub async fn serve_on_dynamic(
  listener: TcpListener,
  notes_url: crate::server::NotesUrl,
  vault: Arc<dyn VaultSearch>,
  store: Guarded<dyn Store>,
  credentials: Credentials,
  config: Option<PathBuf>,
) -> Result<()> {
  let address = listener.local_addr().map_err(|source| Error::Serve { source })?;
  if address.ip() != credentials.address() {
    return Err(Error::Serve {
      source: IOError::new(
        std::io::ErrorKind::InvalidInput,
        "local web app requires its loopback address",
      ),
    });
  }
  let access = Access {
    address,
    host: address.to_string(),
    origin: format!("http://{address}"),
    credentials,
  };
  let router = local_router(notes_url, vault, store, config.as_deref())
    .route(ISSUE_BOOTSTRAP, post(issue_open))
    .route("/_open/{token}", get(|| async { StatusCode::NOT_FOUND }))
    .layer(Extension(access.clone()))
    .layer(from_fn_with_state(access, authorize));
  axum::serve(listener, router)
    .await
    .map_err(|source| Error::Serve { source })
}

async fn authorize(State(access): State<Access>, request: Request, next: Next) -> Response {
  let mut response = authorize_request(&access, request, next).await;
  let headers = response.headers_mut();
  headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
  headers
    .entry(header::REFERRER_POLICY)
    .or_insert(HeaderValue::from_static("same-origin"));
  headers.insert(
    header::CONTENT_SECURITY_POLICY,
    HeaderValue::from_static("frame-ancestors 'none'"),
  );
  headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
  response
}

async fn authorize_request(access: &Access, request: Request, next: Next) -> Response {
  let headers = request.headers();
  if !header_matches(headers, header::HOST, &access.host) {
    return StatusCode::NOT_FOUND.into_response();
  }
  // §4.1: a bearer-carrying API request authenticates in the API layer
  // (401 for anything it cannot verify), so it passes this page gate.
  // The Origin check below exists to stop cookies being replayed by a
  // browser; a header no browser attaches on its own is not CSRF-able.
  if is_api_path(request.uri().path()) && headers.contains_key(header::AUTHORIZATION) {
    return next.run(request).await;
  }
  if request.uri().path() == ISSUE_BOOTSTRAP {
    let authorized = headers
      .get(header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .and_then(|value| value.strip_prefix("Bearer "))
      .is_some_and(|token| equal_token(&access.credentials.session, token));
    if request.method() != Method::POST || !authorized {
      return StatusCode::NOT_FOUND.into_response();
    }
    return next.run(request).await;
  }
  if let Some(token) = request.uri().path().strip_prefix(BOOTSTRAP) {
    if request.method() != Method::GET || !access.credentials.redeem(token) {
      return StatusCode::NOT_FOUND.into_response();
    }
    let title = crate::pages::layout::browser_title(configuration::APP_NAME);
    let page = format!(
      "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content='0;url=/'>\
       <title>{title}</title><a href=/>Open {name}</a>",
      name = configuration::APP_NAME
    );
    let mut response = Html(page).into_response();
    let cookie = format!(
      "{COOKIE}={}; Path=/; HttpOnly; SameSite=Strict",
      access.credentials.session
    );
    response.headers_mut().insert(
      header::SET_COOKIE,
      HeaderValue::from_str(&cookie).expect("session cookie contains only ASCII token characters"),
    );
    response
      .headers_mut()
      .insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    return response;
  }
  if !has_session(headers, &access.credentials.session) {
    return StatusCode::NOT_FOUND.into_response();
  }
  if !matches!(*request.method(), Method::GET | Method::HEAD)
    && !header_matches(headers, header::ORIGIN, &access.origin)
  {
    return StatusCode::FORBIDDEN.into_response();
  }
  next.run(request).await
}

async fn issue_open(Extension(access): Extension<Access>, request: Request) -> Response {
  let token = request
    .headers()
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default();
  match access.credentials.issue_open_url(access.address, token) {
    Ok(Some(url)) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], url).into_response(),
    Ok(None) => StatusCode::NOT_FOUND.into_response(),
    Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
  }
}

/// Ask an active local app for a fresh one-use browser bootstrap URL.
///
/// # Errors
/// Returns an error if the local app rejects the owner session or its response is invalid.
pub async fn request_open_url(address: SocketAddrV4, session: &str) -> StdResult<String, IOError> {
  let address = SocketAddr::V4(address);
  let host = address.to_string();
  let mut stream = TcpStream::connect(address).await?;
  let request = format!(
    "POST {ISSUE_BOOTSTRAP} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {session}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
  );
  stream.write_all(request.as_bytes()).await?;
  let mut response = Vec::new();
  stream.read_to_end(&mut response).await?;
  let response = String::from_utf8(response).map_err(IOError::other)?;
  let (headers, body) = response.split_once("\r\n\r\n").ok_or_else(|| {
    IOError::other(format!(
      "private app returned an invalid browser launch response: {}",
      response.lines().next().unwrap_or("empty response")
    ))
  })?;
  if !headers.lines().next().is_some_and(|line| line.contains(" 200 ")) {
    return Err(IOError::other("private app refused to prepare a browser launch"));
  }
  let url = body.trim();
  let prefix = format!("http://{address}{BOOTSTRAP}");
  let token = url
    .strip_prefix(&prefix)
    .ok_or_else(|| IOError::other("private app returned an invalid browser launch URL"))?;
  if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
    return Err(IOError::other("private app returned an invalid browser launch token"));
  }
  Ok(url.to_owned())
}

/// Whether `path` is the §3.4 JSON surface: `/api/v1` itself or a
/// route beneath it (never a lookalike such as `/api/v1beta`).
fn is_api_path(path: &str) -> bool {
  path
    .strip_prefix("/api/v1")
    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn has_session(headers: &HeaderMap, token: &str) -> bool {
  headers.get_all(header::COOKIE).iter().any(|value| {
    value.to_str().is_ok_and(|value| {
      value.split(';').any(|cookie| {
        cookie
          .trim()
          .split_once('=')
          .is_some_and(|(name, value)| name == COOKIE && equal_token(token, value))
      })
    })
  })
}

fn header_matches(headers: &HeaderMap, name: header::HeaderName, expected: &str) -> bool {
  let mut values = headers.get_all(name).iter();
  values.next().is_some_and(|value| value == expected) && values.next().is_none()
}

fn equal_token(expected: &str, actual: &str) -> bool {
  expected.as_bytes().ct_eq(actual.as_bytes()).into()
}

fn random_token() -> StdResult<String, Error> {
  let mut random = [0; 32];
  getrandom(&mut random).map_err(|source| Error::RandomGeneration { source })?;
  let mut encoded = String::with_capacity(random.len() * 2);
  for byte in random {
    write!(encoded, "{byte:02x}").expect("writing to a string cannot fail");
  }
  Ok(encoded)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn fixed_container_credentials_require_loopback() {
    let credentials = Credentials::fixed(Ipv4Addr::LOCALHOST).unwrap();
    assert_eq!(credentials.address(), Ipv4Addr::LOCALHOST);
    assert!(Credentials::fixed(Ipv4Addr::new(10, 0, 0, 2)).is_err());
  }

  #[test]
  fn browser_launch_is_single_use_and_expires() {
    let mut credentials = Credentials::new().unwrap();
    let address = SocketAddr::from((credentials.address(), 1234));
    let launch = credentials.open_url(address).unwrap();
    let token = launch.rsplit('/').next().unwrap();
    assert!(!credentials.redeem(&credentials.session));
    assert!(credentials.redeem(token));
    assert!(!credentials.redeem(token));
    assert!(credentials.open_url(address).is_none());

    credentials = Credentials::new().unwrap();
    let address = SocketAddr::from((credentials.address(), 1234));
    let launch = credentials.open_url(address).unwrap();
    if let Ok(mut bootstrap) = credentials.bootstrap.lock()
      && let Some(bootstrap) = bootstrap.as_mut()
    {
      bootstrap.expires = Instant::now();
    }
    assert!(credentials.open_url(address).is_none());
    assert!(!credentials.redeem(launch.rsplit('/').next().unwrap()));
  }

  #[test]
  fn session_cookie_requires_the_exact_name_and_value() {
    let mut headers = HeaderMap::new();
    headers.insert(
      header::COOKIE,
      HeaderValue::try_from(format!("other=token; {COOKIE}=wrong")).expect("cookie header"),
    );
    assert!(!has_session(&headers, "token"));
    headers.append(
      header::COOKIE,
      HeaderValue::try_from(format!("{COOKIE}=token; other=wrong")).expect("cookie header"),
    );
    assert!(has_session(&headers, "token"));
    assert!(!has_session(&headers, "token-suffix"));
  }

  #[test]
  fn issuing_a_browser_bootstrap_requires_and_rotates_the_owner_token() {
    let credentials = Credentials::new().unwrap();
    let address = SocketAddr::from((credentials.address(), 1234));
    assert!(credentials.issue_open_url(address, "wrong token").unwrap().is_none());

    let first = credentials
      .issue_open_url(address, credentials.session_token())
      .unwrap()
      .unwrap();
    let second = credentials
      .issue_open_url(address, credentials.session_token())
      .unwrap()
      .unwrap();
    let first_token = first.rsplit('/').next().unwrap();
    let second_token = second.rsplit('/').next().unwrap();

    assert_ne!(first_token, second_token);
    assert!(!credentials.redeem(first_token));
    assert!(credentials.redeem(second_token));
    assert!(!credentials.redeem(second_token));
  }

  #[test]
  fn poisoned_bootstrap_lock_drops_secret_bearing_guard_from_error() {
    let credentials = Credentials::new().unwrap();
    let bootstrap_token = credentials.bootstrap.lock().unwrap().as_ref().unwrap().token.clone();
    let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      let _guard = credentials.bootstrap.lock().unwrap();
      panic!("poison bootstrap lock");
    }));
    assert!(poisoned.is_err());

    let address = SocketAddr::from((credentials.address(), 1234));
    let error = credentials
      .issue_open_url(address, credentials.session_token())
      .unwrap_err();

    assert_eq!(error.to_string(), "private browser launch state is unavailable");
    assert!(!format!("{error:?}").contains(&bootstrap_token));
  }

  #[test]
  fn api_paths_are_exact() {
    assert!(is_api_path("/api/v1"));
    assert!(is_api_path("/api/v1/search"));
    assert!(!is_api_path("/api/v1beta"));
    assert!(!is_api_path("/api"));
    assert!(!is_api_path("/vault"));
  }

  #[tokio::test]
  async fn bearer_carrying_api_requests_pass_the_page_gate() {
    use {
      axum::body::Body,
      tower::ServiceExt,
    };

    fn gate_request(host: &str, uri: &str, bearer: bool) -> Request<Body> {
      let mut builder = Request::builder().uri(uri).header(header::HOST, host);
      if bearer {
        builder = builder.header(header::AUTHORIZATION, "Bearer v1.a.b");
      }
      builder.body(Body::empty()).expect("request")
    }

    let credentials = Credentials::new().unwrap();
    let address = SocketAddr::from((credentials.address(), 4261));
    let host = address.to_string();
    let access = Access {
      address,
      host: host.clone(),
      origin: format!("http://{address}"),
      credentials,
    };
    let router = Router::new()
      .route("/api/v1/whoami", get(|| async { StatusCode::OK }))
      .route("/vault", get(|| async { StatusCode::OK }))
      .layer(from_fn_with_state(access, authorize));

    // A bearer header reaches the API without a browser session.
    let response = router
      .clone()
      .oneshot(gate_request(&host, "/api/v1/whoami", true))
      .await
      .expect("response");
    assert_eq!(response.status(), StatusCode::OK);

    // Without the header the session gate still hides the API.
    let response = router
      .clone()
      .oneshot(gate_request(&host, "/api/v1/whoami", false))
      .await
      .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // A bearer header never opens the pages.
    let response = router
      .clone()
      .oneshot(gate_request(&host, "/vault", true))
      .await
      .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // Lookalike paths do not bypass the gate either.
    let response = router
      .oneshot(gate_request(&host, "/api/v1beta", true))
      .await
      .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
  }
}
