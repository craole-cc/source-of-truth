//! Hosts the desktop browser session on its own loopback address.

use crate::__internal::prelude::*;

const COOKIE: &str = "sot_local";
const BOOTSTRAP: &str = "/_open/";

/// Credentials for the browser opened by the local application process.
#[derive(Clone)]
pub struct Credentials {
  address: Ipv4Addr,
  bootstrap: Arc<Mutex<Option<String>>>,
  expires: Instant,
  session: String,
  opened: Arc<Notify>,
}

impl Credentials {
  /// Generate independent credentials for bootstrap and the browser session.
  ///
  /// # Errors
  /// Returns an error if the OS cannot supply random bytes.
  pub fn new() -> StdResult<Self, IOError> {
    let mut host = [0; 3];
    getrandom(&mut host).map_err(|error| IOError::other(error.to_string()))?;
    // Cookies are scoped by host rather than port. Keep the private session on
    // its own loopback host, outside the ordinary 127.0.0.* addresses.
    let address = Ipv4Addr::new(127, 64 | (host[0] & 63), host[1], host[2]);
    Self::resume(address, random_token()?)
  }

  /// Reuse a private host and cookie with a fresh one-use browser bootstrap.
  ///
  /// # Errors
  /// Returns an error if the stored credentials are invalid or random bytes are unavailable.
  pub fn resume(address: Ipv4Addr, session: String) -> StdResult<Self, IOError> {
    if !matches!(address.octets(), [127, 64..=127, _, _])
      || session.len() != 64
      || !session.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
      return Err(IOError::new(
        std::io::ErrorKind::InvalidData,
        "invalid private browser session",
      ));
    }
    Ok(Self {
      address,
      bootstrap: Arc::new(Mutex::new(Some(random_token()?))),
      expires: Instant::now() + Duration::from_secs(90),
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
    if address.ip() != self.address || Instant::now() >= self.expires {
      return None;
    }
    let bootstrap = self.bootstrap.lock().ok()?.clone()?;
    Some(format!("http://{address}{BOOTSTRAP}{bootstrap}"))
  }

  fn redeem(&self, token: &str) -> bool {
    let Ok(mut bootstrap) = self.bootstrap.lock() else {
      return false;
    };
    if Instant::now() < self.expires
      && bootstrap
        .as_deref()
        .is_some_and(|expected| equal_token(expected, token))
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
  credentials: Credentials,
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
    host: address.to_string(),
    origin: format!("http://{address}"),
    credentials,
  };
  let router = local_router(notes_url, vault)
    .route("/_open/{token}", get(|| async { StatusCode::NOT_FOUND }))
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
  if let Some(token) = request.uri().path().strip_prefix(BOOTSTRAP) {
    if request.method() != Method::GET || !access.credentials.redeem(token) {
      return StatusCode::NOT_FOUND.into_response();
    }
    let mut response = Html(
      "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content='0;url=/'>\
       <title>Source of Truth</title><a href=/>Open Source of Truth</a>",
    )
    .into_response();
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

fn random_token() -> StdResult<String, IOError> {
  let mut random = [0; 32];
  getrandom(&mut random).map_err(|error| IOError::other(error.to_string()))?;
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
    credentials.expires = Instant::now();
    assert!(credentials.open_url(address).is_none());
    assert!(!credentials.redeem(launch.rsplit('/').next().unwrap()));
  }

  #[test]
  fn session_cookie_requires_the_exact_name_and_value() {
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, HeaderValue::from_static("other=token; sot_local=wrong"));
    assert!(!has_session(&headers, "token"));
    headers.append(header::COOKIE, HeaderValue::from_static("sot_local=token; other=wrong"));
    assert!(has_session(&headers, "token"));
    assert!(!has_session(&headers, "token-suffix"));
  }
}
