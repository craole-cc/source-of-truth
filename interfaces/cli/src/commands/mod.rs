//! Command parsing and execution.

mod arguments;
mod audit;
mod core;
mod grant;
mod invite;
mod mcp;
mod token;

pub use self::core::main;
