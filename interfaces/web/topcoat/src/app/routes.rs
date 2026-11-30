use crate::__internal::prelude::*;

pub fn router(notes_url: Option<String>) -> Router {
  Router::new()
    .route(home::ROUTE, get(home::view))
    .route(notes::ROUTE, get(notes::view))
    .route(app::ROUTE_STYLESHEET, get(app::stylesheet))
    .route(app::ROUTE_TAILWIND, get(app::tailwind))
    .layer(Extension(notes_url))
}
