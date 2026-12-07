use std::process::ExitCode;

use clap::ArgMatches;

use super::legacy;

pub fn run(command: &str, matches: &ArgMatches) -> ExitCode {
    match legacy::args(command, matches) {
        Ok(args) => legacy::status(legacy::propose(args)),
        Err(error) => legacy::parse_error(error),
    }
}
