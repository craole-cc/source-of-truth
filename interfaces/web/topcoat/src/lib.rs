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
mod public_notes;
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
          Query as AxumQuery,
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
      configuration::Error as ConfigurationError,
      content::projection::Error as ProjectionError,
      getrandom::{
        Error as RandomError,
        getrandom,
      },
      macros::export_module,
      pulldown_cmark::{
        Event as MarkdownEvent,
        Options as MarkdownOptions,
        Parser as MarkdownParser,
        html as markdown_html,
      },
      std::{
        fmt::Write as FmtWrite,
        net::{
          SocketAddr,
          SocketAddrV4,
        },
        process::{
          Command,
          ExitStatus,
        },
        string::FromUtf8Error,
        sync::Mutex,
        time::{
          Duration,
          Instant,
        },
      },
      subtle::ConstantTimeEq,
      tokio::sync::{
        Notify,
        Semaphore,
      },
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
      configuration::server_port,
      content::working::split_markdown,
      miette::Result as MietteResult,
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
          Unescaped,
          View,
          ViewExt,
          view,
        },
      },
      web_shared::_prelude::{
        app_content::BRAND,
        *,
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
