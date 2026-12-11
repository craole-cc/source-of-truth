use sot_web_topcoat as web;

#[test]
fn server_exports_are_available_at_the_crate_root() {
  let _: fn(Option<String>) -> axum::Router = web::server::router;
  let _: fn(Option<String>) -> axum::Router = web::server::__internal::prelude::router;
  let _: fn(Option<String>) -> axum::Router = web::prelude::web_topcoat_server_router;
  let _: fn(Option<String>) -> axum::Router = web::web_topcoat_server_router;
  let _ = web::server::serve;
  let _ = web::server::serve_on;
  let _ = web::web_topcoat_server_serve;
  let _ = web::web_topcoat_server_serve_on;
}

#[tokio::test]
async fn public_site_serves_developer_pages_and_pdf() {
  use {
    axum::{
      body::{
        Body,
        to_bytes,
      },
      http::{
        Request,
        StatusCode,
        header,
      },
    },
    tower::ServiceExt,
  };
  for (path, content_type, marker) in [
    ("/docs", "text/html", "Developer guide"),
    ("/presentation", "text/html", "Source of Truth"),
    ("/presentation.pdf", "application/pdf", "%PDF-"),
  ] {
    let response = web::server::router(None)
      .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
      .await
      .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    assert!(
      response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with(content_type)
    );
    let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    assert!(
      body.windows(marker.len()).any(|window| window == marker.as_bytes()),
      "{path}"
    );
  }
}

#[tokio::test]
async fn public_homepage_links_to_public_resources_without_private_search() {
  use {
    axum::{
      body::{
        Body,
        to_bytes,
      },
      http::{
        Request,
        StatusCode,
      },
    },
    tower::ServiceExt,
  };

  let response = web::server::router(None)
    .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
    .await
    .unwrap();
  assert_eq!(response.status(), StatusCode::OK);
  let html = String::from_utf8(to_bytes(response.into_body(), 2_000_000).await.unwrap().to_vec()).unwrap();

  assert!(html.contains("<main"));
  assert!(html.contains("href=\"/docs\""));
  assert!(html.contains("href=\"/presentation.pdf\""));
  assert!(!html.contains("href=\"/vault\""));
}
