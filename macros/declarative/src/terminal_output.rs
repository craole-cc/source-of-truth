/// Install a fallback formatter only when the application has no global subscriber.
pub fn ensure_subscriber() {
  if !tracing::dispatcher::has_been_set() {
    let _ = tracing_subscriber::fmt()
      .with_max_level(tracing::Level::TRACE)
      .try_init();
  }
}

#[macro_export]
macro_rules! trace {
  ($($arg:tt)*) => {{
    $crate::__internal::prelude::ensure_subscriber();
    $crate::__internal::prelude::tracing::trace!($($arg)*);
  }};
}

#[macro_export]
macro_rules! debug {
  ($($arg:tt)*) => {{
    $crate::__internal::prelude::ensure_subscriber();
    $crate::__internal::prelude::tracing::debug!($($arg)*);
  }};
}

#[macro_export]
macro_rules! info {
  ($($arg:tt)*) => {{
    $crate::__internal::prelude::ensure_subscriber();
    $crate::__internal::prelude::tracing::info!($($arg)*);
  }};
}

#[macro_export]
macro_rules! warn {
  ($($arg:tt)*) => {{
    $crate::__internal::prelude::ensure_subscriber();
    $crate::__internal::prelude::tracing::warn!($($arg)*);
  }};
}

#[macro_export]
macro_rules! error_log {
  ($($arg:tt)*) => {{
    $crate::__internal::prelude::ensure_subscriber();
    $crate::__internal::prelude::tracing::error!($($arg)*);
  }};
}
