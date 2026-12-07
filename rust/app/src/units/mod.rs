//! Written by `rust-anything app lift`: every command is answered in Rust.

use std::process::ExitCode;

use clap::ArgMatches;

mod git_host;
mod legacy;
mod server;
mod settings;

pub fn dispatch(command: &str, matches: &ArgMatches) -> Option<ExitCode> {
    match command {
        "check-provider" | "apply" | "describe" | "serve" | "lanolin" => {
            Some(settings::run(command, matches))
        }
        "propose" => Some(git_host::run(command, matches)),
        _ => None,
    }
}
