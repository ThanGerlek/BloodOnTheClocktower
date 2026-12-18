//! Behavioral tests for the single-day simulator.
//!
//! `signatures.rs` only names the public API. This crate calls it.

mod common;

#[path = "layers/beliefs.rs"]
mod beliefs;
#[path = "layers/cells.rs"]
mod cells;
#[path = "layers/claims.rs"]
mod claims;
#[path = "layers/driven.rs"]
mod driven;
#[path = "layers/matchups.rs"]
mod matchups;
#[path = "layers/policies.rs"]
mod policies;
#[path = "layers/process.rs"]
mod process;
#[path = "layers/properties.rs"]
mod properties;
#[path = "layers/public_data.rs"]
mod public_data;
