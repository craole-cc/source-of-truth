use crate::_prelude::*;

pub fn router(notes_url: Option<String>) -> Router {
  Router::new()
    .route(home::ROUTE, get(home::page))
    .route(notes::ROUTE, get(notes::page))
    .route(app::ROUTE_STYLESHEET, get(app::stylesheet))
    .route(app::ROUTE_TAILWIND, get(app::tailwind))
    .layer(Extension(notes_url))
}
