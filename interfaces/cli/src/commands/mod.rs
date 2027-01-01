//! Command parsing and execution.

mod agent;
mod arguments;
mod audit;
mod core;
mod grant;
mod invite;
mod mcp;
mod proposal;
mod token;

pub use self::core::main;
