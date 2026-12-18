//! One terminal session of a single-day game.
//!
//! [`run_session`] loads a JSON config, opens a socket per watched seat, and
//! drives [`sim::play_driven`]. [`attach`] copies a terminal onto one of those sockets.

mod claim;
mod config;
mod draw;
mod session;
mod wizard;

pub use claim::{explain, parse_claim, Parsed};
pub use config::{load, resolve_seats, Assignment, Controller, Loaded, SeatPlan};
pub use session::{attach, run_session};

/// `play [--trace] <game.json>` or `play attach <socket>`.
pub fn main_args(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let Some(first) = args.next() else {
        return Err(usage());
    };
    if first == "attach" {
        let path = args.next().ok_or_else(usage)?;
        return attach(std::path::Path::new(&path));
    }
    if first == "wizard" {
        let path = args.next().unwrap_or_else(|| "game.json".to_string());
        return wizard::run(std::path::Path::new(&path));
    }
    let (trace, path) = if first == "--trace" {
        (true, args.next().ok_or_else(usage)?)
    } else {
        (false, first)
    };
    let text = std::fs::read_to_string(&path).map_err(|err| format!("{path}: {err}"))?;
    run_session(&text, std::path::Path::new("session"), trace)
}

fn usage() -> String {
    "usage: play [--trace] <game.json>\n       play wizard [game.json]\n       play attach <socket>"
        .to_string()
}
