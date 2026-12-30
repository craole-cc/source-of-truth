//! Read-only public notes from a pinned, flag-validated Git projection.

use crate::{
  __internal::prelude::*,
  pages::{
    layout::{
      site_footer,
      site_header,
    },
    notes::notes_stylesheet,
  },
};

#[derive(Clone)]
struct Source {
  root: PathBuf,
  config: Option<PathBuf>,
  permits: Arc<Semaphore>,
}

pub fn routes(root: PathBuf, config: Option<PathBuf>) -> Router {
  Router::new()
    .route("/notes", get(view))
    .route("/styles/notes.css", get(notes_stylesheet))
    .layer(Extension(Source {
      root,
      config,
      permits: Arc::new(Semaphore::new(4)),
    }))
}

fn git(repository: &Path, args: &[&str]) -> Result<Vec<u8>> {
  let mut command = Command::new("git");
  for name in [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_PREFIX",
  ] {
    command.env_remove(name);
  }
  let output = command
    .env("GIT_NO_REPLACE_OBJECTS", "1")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_ALLOW_PROTOCOL", "")
    .arg("-C")
    .arg(repository)
    .args(args)
    .output()
    .map_err(|source| Error::PublicNotesGit { source })?;
  if !output.status.success() {
    return Err(Error::PublicNotesGitStatus { status: output.status });
  }
  Ok(output.stdout)
}

enum NotesPage {
  Index(Vec<(String, String)>),
  Entry(String),
}

fn is_markdown(path: &str) -> bool {
  Path::new(path)
    .extension()
    .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

fn render(source: &Source, path: Option<&str>) -> Result<NotesPage> {
  let vault = configuration::resolve_vault_with_config(&source.root, source.config.as_deref())?;
  render_vault(&vault.git, &vault.rel, path)
}

fn render_vault(repository: &Path, prefix: &str, path: Option<&str>) -> Result<NotesPage> {
  let revision = String::from_utf8(git(repository, &["rev-parse", "--verify", "HEAD^{commit}"])?)
    .map_err(|source| Error::PublicNotesText { source })?;
  let revision = revision.trim();
  let selected = content::projection::select(Path::new("git"), repository, revision, prefix, "public")
    .map_err(|source| Error::PublicNotesProjection { source })?;
  if let Some(path) = path {
    let item = selected
      .iter()
      .find(|item| item.staged_path == path && is_markdown(path))
      .ok_or(Error::PublicNotesMissing)?;
    let object = format!("{revision}:{}", item.repository_path);
    let text = String::from_utf8(git(repository, &["cat-file", "blob", &object])?)
      .map_err(|source| Error::PublicNotesText { source })?;
    Ok(NotesPage::Entry(text))
  } else {
    let entries = selected
      .into_iter()
      .filter(|item| is_markdown(&item.staged_path))
      .map(|item| {
        let encoded: String = form_urlencoded::byte_serialize(item.staged_path.as_bytes()).collect();
        (item.staged_path, format!("/notes?path={encoded}"))
      })
      .collect();
    Ok(NotesPage::Index(entries))
  }
}

async fn view(Extension(source): Extension<Source>, AxumQuery(query): AxumQuery<HashMap<String, String>>) -> Response {
  let Ok(permit) = source.permits.clone().try_acquire_owned() else {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  };
  let path = query.get("path").cloned();
  match tokio::task::spawn_blocking(move || {
    let _permit = permit;
    render(&source, path.as_deref())
  })
  .await
  {
    Ok(Ok(page)) => render_page(page).await,
    Ok(Err(Error::PublicNotesMissing)) => StatusCode::NOT_FOUND.into_response(),
    Ok(Err(error)) => {
      eprintln!("Public Notes unavailable: {error}");
      StatusCode::SERVICE_UNAVAILABLE.into_response()
    }
    Err(error) => {
      eprintln!("Public Notes task failed: {error}");
      StatusCode::SERVICE_UNAVAILABLE.into_response()
    }
  }
}

async fn render_page(page: NotesPage) -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    "Public Notes",
    None,
    "/styles/notes.css",
    "notes-page",
    view! {
        (site_header(cx, true, false))
        <main class="notes-main">
            <h1>"Public Notes"</h1>
            if let NotesPage::Index(entries) = &page {
                <ul class="notes-list">
                    for (path, href) in entries {
                        <li><a class="notes-link" href=(href.as_str())>(path.as_str())</a></li>
                    }
                </ul>
            }
            if let NotesPage::Entry(text) = &page {
                <p><a class="notes-backlink" href="/notes">"All public notes"</a></p>
                <pre class="notes-entry">(text.as_str())</pre>
            }
        </main>
        (site_footer(cx, true, false))
    },
  );
  match document.single().await {
    Ok(rendered) => Html(rendered.render(cx)).into_response(),
    Err(error) => {
      eprintln!("Public Notes rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    tower::ServiceExt,
  };

  #[tokio::test]
  async fn public_notes_does_not_accept_writes() {
    let response = routes(
      PathBuf::from("/nonexistent"),
      Some(PathBuf::from("/nonexistent/config.toml")),
    )
    .oneshot(
      axum::http::Request::builder()
        .method("POST")
        .uri("/notes")
        .body(axum::body::Body::empty())
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
  }

  #[tokio::test]
  async fn unavailable_vault_fails_closed() {
    let response = routes(
      PathBuf::from("/nonexistent"),
      Some(PathBuf::from("/nonexistent/config.toml")),
    )
    .oneshot(
      axum::http::Request::builder()
        .uri("/notes")
        .body(axum::body::Body::empty())
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
  }

  #[tokio::test]
  async fn only_committed_public_notes_are_served_and_html_is_escaped() {
    let dir = std::env::temp_dir().join(format!("app-public-notes-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("public")).unwrap();
    std::fs::create_dir_all(dir.join("private")).unwrap();
    assert!(Command::new("git").arg("init").arg(&dir).status().unwrap().success());
    std::fs::write(
      dir.join("public/a.md"),
      "---\nid: fact-a\ntype: fact\nvisibility: public\n---\n<script>committed</script>\n",
    )
    .unwrap();
    std::fs::write(
      dir.join("private/secret.md"),
      "---\nid: fact-secret\ntype: fact\nvisibility: private\n---\nsecret\n",
    )
    .unwrap();
    assert!(git(&dir, &["add", "."]).is_ok());
    assert!(
      git(
        &dir,
        &[
          "-c",
          "user.name=Test",
          "-c",
          "user.email=test@example.invalid",
          "commit",
          "-m",
          "test"
        ]
      )
      .is_ok()
    );
    std::fs::write(dir.join("public/a.md"), "uncommitted secret").unwrap();
    let NotesPage::Index(listing) = render_vault(&dir, "", None).unwrap() else {
      panic!("expected listing")
    };
    assert!(listing.iter().any(|(path, _)| path == "a.md"));
    assert!(!listing.iter().any(|(path, _)| path.contains("secret.md")));
    let page = render_vault(&dir, "", Some("a.md")).unwrap();
    let response = render_page(page).await;
    let bytes = axum::body::to_bytes(response.into_body(), 2_000_000).await.unwrap();
    let html = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(html.contains("&lt;script&gt;committed&lt;/script&gt;"));
    assert!(!html.contains("uncommitted secret"));
    assert!(html.contains("class=\"notes-main\""));
    assert!(html.contains("class=\"notes-backlink\""));
    assert!(html.contains("class=\"notes-entry\""));
    let index_response = render_page(NotesPage::Index(listing)).await;
    let index_bytes = axum::body::to_bytes(index_response.into_body(), 2_000_000)
      .await
      .unwrap();
    let index_html = String::from_utf8(index_bytes.to_vec()).unwrap();
    assert!(index_html.contains("<h1>Public Notes</h1>"));
    assert!(index_html.contains("class=\"notes-list\""));
    assert!(index_html.contains("class=\"notes-link\""));
    assert!(matches!(
      render_vault(&dir, "", Some("../private/secret.md")),
      Err(Error::PublicNotesMissing)
    ));
    std::fs::remove_dir_all(dir).unwrap();
  }
}
