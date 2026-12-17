//! §3.4 HTTP surface (feature `http`): the `/api/v1` JSON router over
//! `Guarded<dyn Store>`.
//!
//! Every route goes through the same gate the pages use; the error
//! envelope is `{ "error": { code, message } }` with the stable
//! [`ErrorCode`] spellings.

use {
  crate::{
    ApiError,
    Draft,
    EntryId,
    ErrorCode,
    Guarded,
    Hit,
    Principal,
    Query,
    Revision,
    Status,
    Store,
    Visibility,
  },
  axum::{
    Extension,
    Json,
    Router,
    extract::{
      Path,
      Query as AxumQuery,
      rejection::JsonRejection,
    },
    http::{
      HeaderMap,
      StatusCode,
      header,
    },
    response::{
      IntoResponse,
      Response,
    },
    routing::{
      get,
      patch,
      post,
    },
  },
  serde::Deserialize,
  serde_json::json,
};

/// Render the stable error envelope of §3.4.
impl IntoResponse for ApiError {
  fn into_response(self) -> Response {
    let status = StatusCode::from_u16(self.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = Json(json!({
      "error": { "code": self.code.as_str(), "message": self.message },
    }));
    (status, body).into_response()
  }
}

fn precondition_required(message: &str) -> Response {
  (
    StatusCode::PRECONDITION_REQUIRED,
    Json(json!({
      "error": { "code": ErrorCode::Validation.as_str(), "message": message },
    })),
  )
    .into_response()
}

fn parse_payload<T: for<'de> Deserialize<'de>>(payload: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
  payload
    .map(|Json(value)| value)
    .map_err(|error| ApiError::validation(error.body_text()))
}

fn revision_header(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
  let value = headers.get(name)?.to_str().ok()?;
  Some(value.trim().trim_matches('"').to_owned())
}

/// `GET /api/v1/whoami` — echoes the principal and its scopes.
async fn whoami(Extension(principal): Extension<Principal>) -> Json<Principal> {
  Json(principal)
}

#[derive(Deserialize)]
struct SearchParams {
  q: Option<String>,
  limit: Option<usize>,
  source: Option<String>,
}

/// `GET /api/v1/search?q=&limit=&source=` — results post-filtered by
/// the gate (`can_read`).
async fn search(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  AxumQuery(params): AxumQuery<SearchParams>,
) -> Result<Json<Vec<Hit>>, ApiError> {
  let query = Query {
    q: params.q.unwrap_or_default(),
    limit: params.limit.unwrap_or(30),
    source: params.source,
  };
  Ok(Json(store.search(&principal, query).await?))
}

/// `GET /api/v1/entries/{id}` — 404/403 per §3.3; `If-None-Match`
/// against the current revision answers `304` (§3.6 polling).
async fn read_entry(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  Path(id): Path<String>,
  headers: HeaderMap,
) -> Response {
  let entry = match store.read(&principal, EntryId::new(&id)).await {
    Ok(entry) => entry,
    Err(error) => return error.into_response(),
  };
  if let Some(expected) = revision_header(&headers, header::IF_NONE_MATCH)
    && expected == entry.revision.as_str()
  {
    return StatusCode::NOT_MODIFIED.into_response();
  }
  Json(entry).into_response()
}

#[derive(Deserialize)]
struct CreateBody {
  id: String,
  #[serde(default)]
  title: String,
  body: String,
  visibility: Visibility,
  base: Option<String>,
  source: Option<String>,
}

/// `POST /api/v1/entries` — create; existing target → 409.
async fn create_entry(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  payload: Result<Json<CreateBody>, JsonRejection>,
) -> Response {
  let body = match parse_payload(payload) {
    Ok(body) => body,
    Err(error) => return error.into_response(),
  };
  let draft = Draft {
    id: EntryId::new(body.id),
    title: body.title,
    body: body.body,
    revision: None,
    base: body.base,
    visibility: body.visibility,
    source: body.source,
  };
  match store.save(&principal, draft).await {
    Ok(entry) => (StatusCode::CREATED, Json(entry)).into_response(),
    Err(error) => error.into_response(),
  }
}

#[derive(Deserialize)]
struct UpdateBody {
  #[serde(default)]
  title: String,
  body: String,
  base: Option<String>,
}

/// `PUT /api/v1/entries/{id}` — `If-Match: <revision>` required
/// (strict CAS without `base`; §3.6 diff3 with `base`). The gate reads
/// the entry's stored visibility; the body carries none.
async fn update_entry(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  Path(id): Path<String>,
  headers: HeaderMap,
  payload: Result<Json<UpdateBody>, JsonRejection>,
) -> Response {
  let Some(revision) = revision_header(&headers, header::IF_MATCH) else {
    return precondition_required("PUT requires If-Match: <revision>.");
  };
  let body = match parse_payload(payload) {
    Ok(body) => body,
    Err(error) => return error.into_response(),
  };
  let draft = Draft {
    id: EntryId::new(id),
    title: body.title,
    body: body.body,
    revision: Some(Revision::new(revision)),
    base: body.base,
    visibility: Visibility::Private,
    source: None,
  };
  match store.save(&principal, draft).await {
    Ok(entry) => Json(entry).into_response(),
    Err(error) => error.into_response(),
  }
}

#[derive(Deserialize)]
struct VisibilityBody {
  to: Visibility,
}

/// `PATCH /api/v1/entries/{id}/visibility` — promote/demote under the
/// same revision CAS as a save.
async fn set_visibility(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  Path(id): Path<String>,
  headers: HeaderMap,
  payload: Result<Json<VisibilityBody>, JsonRejection>,
) -> Response {
  let Some(revision) = revision_header(&headers, header::IF_MATCH) else {
    return precondition_required("PATCH visibility requires If-Match: <revision>.");
  };
  let body = match parse_payload(payload) {
    Ok(body) => body,
    Err(error) => return error.into_response(),
  };
  match store
    .set_visibility(&principal, EntryId::new(id), body.to, Revision::new(revision))
    .await
  {
    Ok(entry) => Json(entry).into_response(),
    Err(error) => error.into_response(),
  }
}

/// `DELETE /api/v1/entries/{id}` — §3.7; git history is the undo.
async fn delete_entry(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  Path(id): Path<String>,
) -> Response {
  match store.delete(&principal, EntryId::new(id)).await {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(error) => error.into_response(),
  }
}

/// `POST /api/v1/admin/refresh` — gated `admin` (§3.3).
async fn refresh(
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
) -> Response {
  match store.refresh(&principal).await {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(error) => error.into_response(),
  }
}

/// `GET /api/v1/status` — index phase and source commit.
async fn status(Extension(store): Extension<Guarded<dyn Store>>) -> Json<Status> {
  Json(store.status().await)
}

/// The §3.4 router: all routes under `/api/v1`, JSON in and out,
/// principal injected by the host (owner session today; the token
/// middleware of §4.1 lands with the `client` feature).
pub fn router(store: Guarded<dyn Store>, principal: Principal) -> Router {
  Router::new()
    .route("/api/v1/whoami", get(whoami))
    .route("/api/v1/search", get(search))
    .route("/api/v1/entries", post(create_entry))
    .route(
      "/api/v1/entries/{id}",
      get(read_entry).put(update_entry).delete(delete_entry),
    )
    .route("/api/v1/entries/{id}/visibility", patch(set_visibility))
    .route("/api/v1/admin/refresh", post(refresh))
    .route("/api/v1/status", get(status))
    .layer(Extension(store))
    .layer(Extension(principal))
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    crate::{
      Entry,
      Phase,
      Role,
    },
    axum::{
      body::Body,
      http::Request,
    },
    serde_json::Value,
    std::sync::{
      Arc,
      Mutex,
      atomic::{
        AtomicBool,
        Ordering,
      },
    },
    tower::util::ServiceExt,
  };

  struct MockStore {
    entry: Mutex<Entry>,
    missing: AtomicBool,
    refreshed: AtomicBool,
  }

  impl MockStore {
    fn new() -> Self {
      Self {
        entry: Mutex::new(Entry {
          id: EntryId::new("internal/note.md"),
          title: "Note".into(),
          content: "---\ntitle: Note\n---\nBody\n".into(),
          revision: Revision::new("rev-1"),
          visibility: Visibility::Internal,
          source: None,
        }),
        missing: AtomicBool::new(false),
        refreshed: AtomicBool::new(false),
      }
    }
  }

  impl Store for MockStore {
    fn search(&self, _principal: &Principal, query: Query) -> crate::VaultFuture<'_, Result<Vec<Hit>, ApiError>> {
      let hits = vec![Hit {
        title: "Note".into(),
        id: EntryId::new("internal/note.md"),
        snippet: "Body".into(),
        score: Some(1.0),
        visibility: Visibility::Internal,
        source: None,
      }]
      .into_iter()
      .filter(|hit| query.q.is_empty() || hit.title.contains(&query.q))
      .collect();
      Box::pin(std::future::ready(Ok(hits)))
    }

    fn read(&self, _principal: &Principal, _id: EntryId) -> crate::VaultFuture<'_, Result<Entry, ApiError>> {
      if self.missing.load(Ordering::SeqCst) {
        return Box::pin(std::future::ready(Err(ApiError::not_found())));
      }
      let entry = self.entry.lock().expect("lock").clone();
      Box::pin(std::future::ready(Ok(entry)))
    }

    fn save(&self, _principal: &Principal, draft: Draft) -> crate::VaultFuture<'_, Result<Entry, ApiError>> {
      if self.missing.load(Ordering::SeqCst) && draft.revision.is_some() {
        return Box::pin(std::future::ready(Err(ApiError::not_found())));
      }
      if let Some(revision) = &draft.revision {
        let current = self.entry.lock().expect("lock").revision.clone();
        if *revision != current {
          return Box::pin(std::future::ready(Err(ApiError::conflict(format!(
            "the entry changed since it was opened; current revision is {current}"
          )))));
        }
      }
      let mut entry = self.entry.lock().expect("lock").clone();
      entry.id = draft.id;
      entry.content = draft.body;
      entry.revision = Revision::new("rev-2");
      *self.entry.lock().expect("lock") = entry.clone();
      Box::pin(std::future::ready(Ok(entry)))
    }

    fn set_visibility(
      &self,
      _principal: &Principal,
      _id: EntryId,
      to: Visibility,
      _revision: Revision,
    ) -> crate::VaultFuture<'_, Result<Entry, ApiError>> {
      let mut entry = self.entry.lock().expect("lock").clone();
      entry.visibility = to;
      entry.revision = Revision::new("rev-3");
      *self.entry.lock().expect("lock") = entry.clone();
      Box::pin(std::future::ready(Ok(entry)))
    }

    fn delete(&self, _principal: &Principal, _id: EntryId) -> crate::VaultFuture<'_, Result<(), ApiError>> {
      if self.missing.load(Ordering::SeqCst) {
        return Box::pin(std::future::ready(Err(ApiError::not_found())));
      }
      Box::pin(std::future::ready(Ok(())))
    }

    fn status(&self) -> crate::VaultFuture<'_, Status> {
      Box::pin(std::future::ready(Status {
        phase: Phase::Ready,
        ready: true,
        last_error: None,
        source_commit: Some("abc123".into()),
      }))
    }

    fn refresh(&self, _principal: &Principal) -> crate::VaultFuture<'_, Result<(), ApiError>> {
      self.refreshed.store(true, Ordering::SeqCst);
      Box::pin(std::future::ready(Ok(())))
    }
  }

  fn owner_router() -> (Router, Arc<MockStore>) {
    let store = Arc::new(MockStore::new());
    let guarded: Guarded<dyn Store> = Guarded::new(store.clone());
    (router(guarded, Principal::owner()), store)
  }

  async fn call(app: Router, request: Request<Body>) -> Response {
    app.oneshot(request).await.expect("router response")
  }

  fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).expect("request")
  }

  fn post(uri: &str) -> Request<Body> {
    Request::builder()
      .method("POST")
      .uri(uri)
      .body(Body::empty())
      .expect("request")
  }

  fn post_json(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
      .method("POST")
      .uri(uri)
      .header("content-type", "application/json")
      .body(Body::from(body.to_owned()))
      .expect("request")
  }

  fn method_json(method: &str, uri: &str, if_match: Option<&str>, body: &str) -> Request<Body> {
    let mut builder = Request::builder()
      .method(method)
      .uri(uri)
      .header("content-type", "application/json");
    if let Some(revision) = if_match {
      builder = builder.header("if-match", revision);
    }
    builder.body(Body::from(body.to_owned())).expect("request")
  }

  fn delete(uri: &str) -> Request<Body> {
    Request::builder()
      .method("DELETE")
      .uri(uri)
      .body(Body::empty())
      .expect("request")
  }

  async fn body_json(response: Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
      .await
      .expect("body");
    serde_json::from_slice(&bytes).expect("JSON body")
  }

  #[tokio::test]
  async fn whoami_echoes_the_owner_scopes() {
    let (app, _) = owner_router();
    let response = call(app, get("/api/v1/whoami")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["scopes"]["admin"], true);
    assert!(body["scopes"]["read"].as_array().expect("read set").len() >= 2);
  }

  #[tokio::test]
  async fn search_returns_gate_filtered_hits() {
    let (app, _) = owner_router();
    let response = call(app, get("/api/v1/search?q=Note&limit=5")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body[0]["id"], "internal/note.md");
    assert_eq!(body[0]["visibility"], "internal");
  }

  #[tokio::test]
  async fn read_entry_serves_200_then_304_for_the_same_revision() {
    let (app, _) = owner_router();
    let response = call(app.clone(), get("/api/v1/entries/internal%2Fnote.md")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["revision"], "rev-1");

    let request = Request::builder()
      .uri("/api/v1/entries/internal%2Fnote.md")
      .header("if-none-match", "rev-1")
      .body(Body::empty())
      .expect("request");
    let response = call(app, request).await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
  }

  #[tokio::test]
  async fn read_missing_entry_is_a_404_envelope() {
    let store = Arc::new(MockStore::new());
    store.missing.store(true, Ordering::SeqCst);
    let guarded: Guarded<dyn Store> = Guarded::new(store);
    let app = router(guarded, Principal::owner());
    let response = call(app, get("/api/v1/entries/absent.md")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "not_found");
  }

  #[tokio::test]
  async fn create_returns_201() {
    let (app, _) = owner_router();
    let response = call(
      app,
      post_json(
        "/api/v1/entries",
        r#"{"id":"internal/new.md","body":"---\ntitle: New\n---\nHi\n","visibility":"internal"}"#,
      ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = body_json(response).await;
    assert_eq!(body["id"], "internal/new.md");
  }

  #[tokio::test]
  async fn update_requires_if_match_and_conflicts_on_a_stale_revision() {
    let (app, _) = owner_router();

    let response = call(
      app.clone(),
      method_json(
        "PUT",
        "/api/v1/entries/internal%2Fnote.md",
        None,
        r#"{"body":"Body v2"}"#,
      ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PRECONDITION_REQUIRED);

    let response = call(
      app.clone(),
      method_json(
        "PUT",
        "/api/v1/entries/internal%2Fnote.md",
        Some("rev-stale"),
        r#"{"body":"Body v2"}"#,
      ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "revision_conflict");
    assert!(body["error"]["message"].as_str().expect("message").contains("rev-1"));

    let response = call(
      app,
      method_json(
        "PUT",
        "/api/v1/entries/internal%2Fnote.md",
        Some("rev-1"),
        r#"{"body":"Body v2"}"#,
      ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["revision"], "rev-2");
  }

  #[tokio::test]
  async fn visibility_patch_and_delete_flow() {
    let (app, store) = owner_router();

    let response = call(
      app.clone(),
      method_json(
        "PATCH",
        "/api/v1/entries/internal%2Fnote.md/visibility",
        Some("rev-2"),
        r#"{"to":"public"}"#,
      ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["visibility"], "public");

    let response = call(app.clone(), delete("/api/v1/entries/internal%2Fnote.md")).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    store.missing.store(true, Ordering::SeqCst);
    let response = call(app, delete("/api/v1/entries/internal%2Fnote.md")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
  }

  #[tokio::test]
  async fn refresh_is_admin_gated() {
    let (app, store) = owner_router();
    let response = call(app, post("/api/v1/admin/refresh")).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(store.refreshed.load(Ordering::SeqCst));

    // Anonymous callers are fail-hidden: the gate answers 404, not 403
    // (§3.3), so an outsider learns nothing about the route.
    let guarded: Guarded<dyn Store> = Guarded::new(Arc::new(MockStore::new()));
    let anonymous = router(guarded, Principal::anonymous());
    let response = call(anonymous, post("/api/v1/admin/refresh")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "not_found");

    // An authenticated non-admin gets the honest 403.
    let guarded: Guarded<dyn Store> = Guarded::new(Arc::new(MockStore::new()));
    let viewer = router(guarded, Principal::session("s", Role::Viewer));
    let response = call(viewer, post("/api/v1/admin/refresh")).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_json(response).await;
    assert_eq!(body["error"]["code"], "forbidden");
  }

  #[tokio::test]
  async fn status_reports_the_index_phase() {
    let (app, _) = owner_router();
    let response = call(app, get("/api/v1/status")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["phase"], "ready");
    assert_eq!(body["source_commit"], "abc123");
  }
}
