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

struct Selected {
  path: String,
  html: String,
}

struct NotesPage {
  entries: Vec<(String, String)>,
  selected: Option<Selected>,
}

struct NoteFile {
  name: String,
  path: String,
  href: String,
}

struct DirEntry {
  name: String,
  dirs: Vec<Self>,
  files: Vec<NoteFile>,
}

/// Render Markdown to HTML for the preview pane. Raw HTML in the source is
/// demoted to text so a note cannot inject markup into the page.
fn render_markdown(markdown: &str) -> String {
  let options = MarkdownOptions::ENABLE_TABLES
    | MarkdownOptions::ENABLE_STRIKETHROUGH
    | MarkdownOptions::ENABLE_TASKLISTS
    | MarkdownOptions::ENABLE_FOOTNOTES;
  let events = MarkdownParser::new_ext(markdown, options).map(|event| match event {
    MarkdownEvent::Html(text) | MarkdownEvent::InlineHtml(text) => MarkdownEvent::Text(text),
    other => other,
  });
  let mut html = String::new();
  markdown_html::push_html(&mut html, events);
  html
}

/// Group the flat projected paths into the folder tree the sidebar shows.
fn build_tree(entries: &[(String, String)]) -> DirEntry {
  let mut root = DirEntry {
    name: String::new(),
    dirs: Vec::new(),
    files: Vec::new(),
  };
  for (path, href) in entries {
    let segments: Vec<&str> = path.split('/').collect();
    let Some((file_name, folders)) = segments.split_last() else {
      continue;
    };
    let mut dir = &mut root;
    for folder in folders {
      let index = if let Some(index) = dir.dirs.iter().position(|child| &child.name == folder) {
        index
      } else {
        dir.dirs.push(DirEntry {
          name: (*folder).to_owned(),
          dirs: Vec::new(),
          files: Vec::new(),
        });
        dir.dirs.len() - 1
      };
      dir = &mut dir.dirs[index];
    }
    dir.files.push(NoteFile {
      name: (*file_name).to_owned(),
      path: path.clone(),
      href: href.clone(),
    });
  }
  root
}

fn note_file_class(file: &NoteFile, selected: Option<&str>) -> &'static str {
  if selected == Some(file.path.as_str()) {
    "notes-file is-active"
  } else {
    "notes-file"
  }
}

fn tree_view<'a>(cx: &'a Cx, dir: &'a DirEntry, selected: Option<&'a str>) -> Child<'a> {
  Child::new(view! {
      for subdir in &dir.dirs {
          <details class="notes-dir" open="">
              <summary class="notes-dir-name">(subdir.name.as_str())</summary>
              (tree_view(cx, subdir, selected))
          </details>
      }
      for file in &dir.files {
          <a class=(note_file_class(file, selected)) href=(file.href.as_str())>(file.name.as_str())</a>
      }
  })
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
  let projected = content::projection::select(Path::new("git"), repository, revision, prefix, "public")
    .map_err(|source| Error::PublicNotesProjection { source })?;
  let entries = projected
    .iter()
    .filter(|item| is_markdown(&item.staged_path))
    .map(|item| {
      let encoded: String = form_urlencoded::byte_serialize(item.staged_path.as_bytes()).collect();
      (item.staged_path.clone(), format!("/notes?path={encoded}"))
    })
    .collect();
  let selected = match path {
    Some(path) => {
      let item = projected
        .iter()
        .find(|item| item.staged_path == path && is_markdown(path))
        .ok_or(Error::PublicNotesMissing)?;
      let object = format!("{revision}:{}", item.repository_path);
      let text = String::from_utf8(git(repository, &["cat-file", "blob", &object])?)
        .map_err(|source| Error::PublicNotesText { source })?;
      Some(Selected {
        path: path.to_owned(),
        html: render_markdown(split_markdown(&text).1),
      })
    }
    None => None,
  };
  Ok(NotesPage { entries, selected })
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
  let NotesPage { entries, selected } = page;
  let tree = build_tree(&entries);
  let selected_path = selected.as_ref().map(|selected| selected.path.clone());
  let selected_html = selected.as_ref().map(|selected| selected.html.clone());
  let has_selection = selected_html.is_some();
  let document = layout(
    cx,
    "Public Notes",
    None,
    "/styles/notes.css",
    "notes-page",
    view! {
        (site_header(cx, true, false))
        <main class="notes-browser">
            <div class="notes-browser-head">
                <h1>"Public Notes"</h1>
                if let Some(path) = &selected_path {
                    <span class="notes-path">(path.as_str())</span>
                }
            </div>
            <div class="notes-panes">
                <aside class="notes-sidebar">
                    <p class="notes-sidebar-title">"Folders and notes"</p>
                    <nav class="notes-tree" aria-label="Folders and notes">
                        (tree_view(cx, &tree, selected_path.as_deref()))
                    </nav>
                </aside>
                <section class="notes-preview">
                    if let Some(html) = selected_html {
                        <p><a class="notes-backlink" href="/notes">"All public notes"</a></p>
                        <div class="notes-entry">(Unescaped::new_unchecked(html))</div>
                    }
                    if !has_selection {
                        <p class="notes-empty">"Select a note from the folder tree to read it here."</p>
                    }
                </section>
            </div>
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
    std::fs::create_dir_all(dir.join("public/sub")).unwrap();
    std::fs::write(
      dir.join("public/sub/b.md"),
      "---\nid: fact-b\ntype: fact\nvisibility: public\n---\n# Bee\n",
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
    let listing = render_vault(&dir, "", None).unwrap();
    assert!(listing.selected.is_none());
    assert!(listing.entries.iter().any(|(path, _)| path == "a.md"));
    assert!(!listing.entries.iter().any(|(path, _)| path.contains("secret.md")));
    let page = render_vault(&dir, "", Some("a.md")).unwrap();
    let response = render_page(page).await;
    let bytes = axum::body::to_bytes(response.into_body(), 2_000_000).await.unwrap();
    let html = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(html.contains("&lt;script&gt;committed&lt;/script&gt;"));
    assert!(!html.contains("uncommitted secret"));
    assert!(!html.contains("fact-a"));
    assert!(html.contains("class=\"notes-browser\""));
    assert!(html.contains("class=\"notes-sidebar\""));
    assert!(html.contains("class=\"notes-tree\""));
    assert!(html.contains("class=\"notes-backlink\""));
    assert!(html.contains("class=\"notes-entry\""));
    assert!(html.contains("class=\"notes-file is-active\""));
    let index_response = render_page(listing).await;
    let index_bytes = axum::body::to_bytes(index_response.into_body(), 2_000_000)
      .await
      .unwrap();
    let index_html = String::from_utf8(index_bytes.to_vec()).unwrap();
    assert!(index_html.contains("<h1>Public Notes</h1>"));
    assert!(index_html.contains("class=\"notes-sidebar\""));
    assert!(index_html.contains("class=\"notes-tree\""));
    assert!(index_html.contains("class=\"notes-file\""));
    assert!(index_html.contains("class=\"notes-empty\""));
    assert!(index_html.contains("Folders and notes"));
    assert!(index_html.contains("class=\"notes-dir-name\""));
    assert!(index_html.contains("b.md"));
    let bee = render_vault(&dir, "", Some("sub/b.md")).unwrap();
    let bee_response = render_page(bee).await;
    let bee_bytes = axum::body::to_bytes(bee_response.into_body(), 2_000_000).await.unwrap();
    let bee_html = String::from_utf8(bee_bytes.to_vec()).unwrap();
    assert!(bee_html.contains("<h1>Bee</h1>"));
    assert!(bee_html.contains("class=\"notes-file is-active\""));
    assert!(!bee_html.contains("fact-b"));
    assert!(matches!(
      render_vault(&dir, "", Some("../private/secret.md")),
      Err(Error::PublicNotesMissing)
    ));
    std::fs::remove_dir_all(dir).unwrap();
  }
}
