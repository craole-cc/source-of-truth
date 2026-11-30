pub use crate::__internal::prelude::notes_content::*;
use crate::__internal::prelude::*;

pub async fn view(Extension(notes_url): Extension<Option<String>>) -> Response {
  let Some(url) = notes_url else {
    return StatusCode::NOT_FOUND.into_response();
  };
  let context = Cx::default();
  let cx = &context;
  let document = view! {
      <!DOCTYPE html>
      <html lang="en">
          <head>
              <meta charset="utf-8">
              <meta name="viewport" content="width=device-width, initial-scale=1">
              <title>(TITLE)</title>
              <link rel="stylesheet" href="/styles/tailwind.css">
              <link rel="stylesheet" href="/styles/landing.css">
          </head>
          <body class="antialiased">
              <div class="flex h-screen flex-col">
                  <header class="site-header shrink-0">
                      <a class="brand" href="/" aria-label=(home_content::LABEL)>
                          <span class="brand-mark" aria-hidden="true">"✳"</span>
                          <span>(app_content::BRAND)</span>
                      </a>
                      <a class="header-link" href="/">(home_content::LABEL)</a>
                  </header>
                  <iframe class="min-h-0 w-full flex-1 border-0" src=(url) title=(TITLE)></iframe>
              </div>
          </body>
      </html>
  };
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("notes page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}
