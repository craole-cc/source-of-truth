use {
  super::validate_remote_url,
  crate::__internal::prelude::*,
};

pub(super) fn create_github_repository(owner: &str, repository: &str, token: &str) -> Result<String> {
  create_github_repository_at("https://api.github.com", owner, repository, token)
}

fn create_github_repository_at(base_url: &str, owner: &str, repository: &str, token: &str) -> Result<String> {
  let client = http_client()?;
  let owner_response = client
    .get(format!("{base_url}/users/{owner}"))
    .header("User-Agent", configuration::APP_SLUG)
    .bearer_auth(token)
    .send()
    .map_err(|error| {
      provider_error(
        "GitHub owner lookup",
        error.status().map_or(0, |status| status.as_u16()),
      )
    })?;
  if !owner_response.status().is_success() {
    return Err(provider_error("GitHub owner lookup", owner_response.status().as_u16()));
  }
  let owner_data = owner_response
    .json::<Value>()
    .map_err(|source| Error::VaultSetupProviderResponse {
      provider: "GitHub",
      operation: "owner lookup",
      source,
    })?;
  let endpoint = if owner_data.get("type").and_then(Value::as_str) == Some("Organization") {
    format!("{base_url}/orgs/{owner}/repos")
  } else {
    let authenticated = client
      .get(format!("{base_url}/user"))
      .header("User-Agent", configuration::APP_SLUG)
      .bearer_auth(token)
      .send()
      .map_err(|error| {
        provider_error(
          "GitHub authenticated user lookup",
          error.status().map_or(0, |status| status.as_u16()),
        )
      })?;
    if !authenticated.status().is_success() {
      return Err(provider_error(
        "GitHub authenticated user lookup",
        authenticated.status().as_u16(),
      ));
    }
    let authenticated = authenticated
      .json::<Value>()
      .map_err(|source| Error::VaultSetupProviderResponse {
        provider: "GitHub",
        operation: "authenticated user lookup",
        source,
      })?;
    if authenticated.get("login").and_then(Value::as_str) != Some(owner) {
      return Err(provider_error(
        "GitHub requested owner does not match the authenticated account",
        403,
      ));
    }
    format!("{base_url}/user/repos")
  };
  let response = client
    .post(endpoint)
    .header("User-Agent", configuration::APP_SLUG)
    .bearer_auth(token)
    .json(&json!({ "name": repository, "private": true }))
    .send()
    .map_err(|error| provider_error("GitHub", error.status().map_or(0, |status| status.as_u16())))?;
  let status = response.status();
  if !status.is_success() {
    return Err(provider_error("GitHub", status.as_u16()));
  }
  let fallback = format!("https://github.com/{owner}/{repository}.git");
  let value = response
    .json::<Value>()
    .map_err(|source| Error::VaultSetupProviderResponse {
      provider: "GitHub",
      operation: "repository creation",
      source,
    })?;
  let url = value.get("clone_url").and_then(Value::as_str).unwrap_or(&fallback);
  if validate_remote_url(url).is_err() {
    return Err(Error::VaultSetupProviderCreated {
      provider: "GitHub",
      remote_url: fallback,
      status: status.as_u16(),
    });
  }
  Ok(url.to_owned())
}

pub(super) fn gitlab_token() -> Result<String> {
  configuration::external("GITLAB_TOKEN")
    .or_else(|_| configuration::external("GITLAB_PRIVATE_TOKEN"))
    .map_err(|source| Error::VaultSetupMissingCredential {
      name: "GITLAB_TOKEN",
      source,
    })
}

pub(super) fn create_gitlab_repository(namespace: &str, repository: &str, token: &str) -> Result<String> {
  create_gitlab_repository_at("https://gitlab.com/api/v4", namespace, repository, token)
}

fn create_gitlab_repository_at(base_url: &str, namespace: &str, repository: &str, token: &str) -> Result<String> {
  let client = http_client()?;
  let namespace_response = client
    .get(format!("{base_url}/namespaces/{}", url_encode(namespace)))
    .bearer_auth(token)
    .send()
    .map_err(|error| {
      provider_error(
        "GitLab namespace lookup",
        error.status().map_or(0, |status| status.as_u16()),
      )
    })?;
  if !namespace_response.status().is_success() {
    return Err(provider_error(
      "GitLab namespace lookup",
      namespace_response.status().as_u16(),
    ));
  }
  let namespace_data = namespace_response
    .json::<Value>()
    .map_err(|source| Error::VaultSetupProviderResponse {
      provider: "GitLab",
      operation: "namespace lookup",
      source,
    })?;
  let namespace_id = namespace_data
    .get("id")
    .and_then(Value::as_u64)
    .ok_or_else(|| provider_error("GitLab namespace lookup", 0))?;
  let response = client
    .post(format!("{base_url}/projects"))
    .bearer_auth(token)
    .json(&json!({ "name": repository, "path": repository, "namespace_id": namespace_id, "visibility": "private" }))
    .send()
    .map_err(|error| provider_error("GitLab", error.status().map_or(0, |status| status.as_u16())))?;
  let status = response.status();
  if !status.is_success() {
    return Err(provider_error("GitLab", status.as_u16()));
  }
  let fallback = format!("https://gitlab.com/{namespace}/{repository}.git");
  let value = response
    .json::<Value>()
    .map_err(|source| Error::VaultSetupProviderResponse {
      provider: "GitLab",
      operation: "repository creation",
      source,
    })?;
  let url = value
    .get("http_url_to_repo")
    .and_then(Value::as_str)
    .unwrap_or(&fallback);
  if validate_remote_url(url).is_err() {
    return Err(Error::VaultSetupProviderCreated {
      provider: "GitLab",
      remote_url: fallback,
      status: status.as_u16(),
    });
  }
  Ok(url.to_owned())
}

fn http_client() -> Result<HttpClient> {
  HttpClient::builder()
    .timeout(Duration::from_secs(20))
    .build()
    .map_err(|source| Error::VaultSetupHttpClient { source })
}

const fn provider_error(provider: &'static str, status: u16) -> Error {
  Error::VaultSetupProvider { provider, status }
}

fn url_encode(value: &str) -> String {
  value
    .bytes()
    .map(|byte| {
      if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
        char::from(byte).to_string()
      } else {
        format!("%{byte:02X}")
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn creates_private_github_org_repository() {
    let (base, server) = mock_server([
      r#"{"type":"Organization"}"#,
      r#"{"clone_url":"https://github.com/example/notes.git"}"#,
    ]);

    let result = create_github_repository_at(&base, "example", "notes", "test-token")
      .expect("mock GitHub repository should be created");
    let requests = server.join().expect("mock server should finish");

    assert_eq!(result, "https://github.com/example/notes.git");
    assert!(requests[0].contains("GET /users/example "));
    assert!(requests[1].contains("POST /orgs/example/repos "));
    assert!(requests[1].contains(r#""private":true"#));
    assert!(requests[1].contains("Bearer test-token"));
  }

  #[test]
  fn rejects_personal_github_owner_mismatch_before_creation() {
    let (base, server) = mock_server([r#"{"type":"User"}"#, r#"{"login":"someone-else"}"#]);

    assert!(create_github_repository_at(&base, "requested", "notes", "test-token").is_err());
    let requests = server.join().expect("mock server should finish");

    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("GET /user "));
  }

  #[test]
  fn creates_private_gitlab_project_in_nested_namespace() {
    let (base, server) = mock_server([
      r#"{"id":42}"#,
      r#"{"http_url_to_repo":"https://gitlab.com/group/subgroup/notes.git"}"#,
    ]);
    let base = format!("{base}/api/v4");

    let result = create_gitlab_repository_at(&base, "group/subgroup", "notes", "test-token")
      .expect("mock GitLab project should be created");
    let requests = server.join().expect("mock server should finish");

    assert_eq!(result, "https://gitlab.com/group/subgroup/notes.git");
    assert!(
      requests[0]
        .to_ascii_lowercase()
        .contains("get /api/v4/namespaces/group%2fsubgroup "),
      "unexpected namespace request: {}",
      requests[0]
    );
    assert!(
      requests[0]
        .to_ascii_lowercase()
        .contains("authorization: bearer test-token")
    );
    assert!(requests[1].contains("POST /api/v4/projects "));
    assert!(
      requests[1]
        .to_ascii_lowercase()
        .contains("authorization: bearer test-token")
    );
    assert!(!requests[0].to_ascii_lowercase().contains("private-token:"));
    assert!(!requests[1].to_ascii_lowercase().contains("private-token:"));
    assert!(requests[1].contains(r#""namespace_id":42"#));
    assert!(requests[1].contains(r#""visibility":"private"#));
  }

  fn mock_server<const N: usize>(responses: [&'static str; N]) -> (String, JoinHandle<Vec<String>>) {
    let listener = StdListener::bind("127.0.0.1:0").expect("mock server should bind");
    let address = listener.local_addr().expect("mock address should be available");
    let server = thread::spawn(move || {
      let mut requests = Vec::new();
      for response in responses {
        let (mut stream, _) = listener.accept().expect("mock request should arrive");
        let request = read_request(&mut stream);
        requests.push(request);
        let body = response.as_bytes();
        write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
          body.len()
        )
        .expect("mock headers should write");
        stream.write_all(body).expect("mock body should write");
      }
      requests
    });
    (format!("http://{address}"), server)
  }

  fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 1024];
    loop {
      let count = stream.read(&mut buffer).expect("request should read");
      if count == 0 {
        break;
      }
      bytes.extend_from_slice(&buffer[..count]);
      let Some(header_end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        continue;
      };
      let headers = String::from_utf8_lossy(&bytes[..header_end]);
      let content_length = headers
        .lines()
        .find_map(|line| {
          line
            .to_ascii_lowercase()
            .strip_prefix("content-length: ")
            .and_then(|value| value.parse::<usize>().ok())
        })
        .unwrap_or(0);
      if bytes.len() >= header_end + 4 + content_length {
        break;
      }
    }
    String::from_utf8_lossy(&bytes).into_owned()
  }
}
