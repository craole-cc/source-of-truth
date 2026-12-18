macros::export_tree! {
  root = "src/lib.rs",
  prefix = "web_topcoat",
  merge = true,
  module_aliases = true,
  overrides {
    pages(module_prefix = "web_topcoat") {
      home(inherit = crate::__internal::prelude::home_content),
      notes(inherit = crate::__internal::prelude::notes_content),
      vault(inherit = crate::__internal::prelude::vault_search_content),
    },
    server(prefix = "server"),
  }
}

pub mod error;
pub mod local;
pub mod pages;
pub mod server;

pub mod __internal {
  pub mod prelude {
    pub use crate::error::{
      Error,
      Report,
      Result,
    };
    pub(crate) use {
      crate::server::local_router,
      axum::{
        extract::{
          Request,
          State,
        },
        http::{
          HeaderMap,
          HeaderValue,
          Method,
        },
        middleware::{
          Next,
          from_fn_with_state,
        },
      },
      getrandom::{
        Error as RandomError,
        getrandom,
      },
      configuration::Error as ConfigurationError,
      macros::export_module,
      std::{
        fmt::Write as FmtWrite,
        net::{
          SocketAddr,
          SocketAddrV4,
        },
        sync::Mutex,
        time::{
          Duration,
          Instant,
        },
      },
      subtle::ConstantTimeEq,
      tokio::sync::Notify,
    };

    export_module!(crate, internal);
    pub use {
      crate::pages::{
        __internal::prelude::*,
        layout::{
          layout,
          layout_with_refresh,
        },
        shared::{
          ROUTE_STYLESHEET as SHARED_STYLESHEET_ROUTE,
          ROUTE_TAILWIND as SHARED_TAILWIND_ROUTE,
          ROUTE_THEME_SCRIPT as SHARED_THEME_SCRIPT_ROUTE,
        },
      },
      axum::{
        Extension,
        Router,
        http::{
          StatusCode,
          header,
        },
        response::{
          Html,
          IntoResponse,
          Response,
        },
        routing::get,
      },
      api::{
        ApiError,
        Draft,
        Entry,
        EntryId,
        ErrorCode,
        Guarded,
        Hit,
        Phase,
        Principal,
        Query,
        Revision,
        Status,
        Store,
        Visibility,
      },
      content::working::split_markdown,
      miette::Result as MietteResult,
      configuration::server_port,
      web_shared::_prelude::{
        app_content::BRAND,
        *,
      },
      std::{
        collections::HashMap,
        io::Error as IOError,
        net::Ipv4Addr,
        num::ParseIntError,
        path::{
          Path,
          PathBuf,
        },
        result::Result as StdResult,
        sync::Arc,
      },
      tokio::net::TcpListener,
      topcoat::{
        context::Cx,
        view::{
          Child,
          View,
          ViewExt,
          view,
        },
      },
    };
  }
}

pub use __internal::prelude as _prelude;

pub mod prelude {
  use crate::__internal::prelude::export_module;

  export_module!(crate, public);
  pub use crate::{
    error::{
      Error as WebTopcoatError,
      Report as WebTopcoatReport,
      Result as WebTopcoatResult,
    },
    pages::prelude::*,
  };
}

pub use {
  _prelude::*,
  prelude::*,
};
