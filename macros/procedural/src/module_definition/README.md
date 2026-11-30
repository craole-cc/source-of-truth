# Attribute macros for creating stable crate and module exports

Invalid public forms produce an explicit diagnostic instead of silently
disappearing from a generated prelude.

```compile_fail
use sot_macros_proc::prelude;

#[prelude(prefix = "app")]
mod colliding {
  pub const TITLE: &str = "one";
  pub const title: &str = "two";
}
```

```compile_fail
use sot_macros_proc::prelude;

#[prelude(prefix = "app")]
pub mod values {
  fn helper() {}
}

fn main() {
  values::prelude::app_helper();
}
```

```compile_fail
use sot_macros_proc::prelude;

mod source {
  pub struct Thing;
}

#[prelude]
mod imported {
  pub use crate::source::*;
}
```

```compile_fail
use sot_macros_proc::prelude;

#[prelude]
mod generated {
  macro_rules! make_item {
    () => { pub struct Generated; };
  }
  make_item!();
}
```

```compile_fail
use sot_macros_proc::prelude;

#[prelude]
mod invalid_name {
  pub fn __() {}
}
```

```compile_fail
use sot_macros_proc::prelude;

#[prelude]
mod overlapping_namespaces {
  pub struct Shared { pub value: u8 }
  pub fn Shared() {}
}
```
