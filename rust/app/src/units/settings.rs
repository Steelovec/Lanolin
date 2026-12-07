use std::process::ExitCode;

use clap::ArgMatches;

use super::{legacy, server};

pub fn run(command: &str, matches: &ArgMatches) -> ExitCode {
    if command == "lanolin" {
        return match crate::cli::command().print_help() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let args = match legacy::args(command, matches) {
        Ok(args) => args,
        Err(error) => return legacy::parse_error(error),
    };
    let result = match command {
        "serve" => server::run(),
        "describe" => legacy::describe(args),
        "check-provider" => legacy::check_provider(),
        "apply" => legacy::apply(),
        _ => return ExitCode::from(2),
    };
    legacy::status(result)
}
