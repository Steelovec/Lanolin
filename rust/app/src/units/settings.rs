//! Validate configuration before handing the pending command work to Python.

use std::{env, ffi::OsString, process::ExitCode};

use clap::ArgMatches;
use settings_rs::port::{HostConfig, ProviderConfig};

pub fn run(command: &str, matches: &ArgMatches) -> ExitCode {
    let args = matches.get_many::<OsString>("args");
    // Preserve argparse's help, flag validation, and error precedence.
    if args.is_none() {
        let lookup = |key: &str| env::var(key).ok();
        let config = match command {
            "check-provider" => ProviderConfig::from_lookup(lookup).map(|_| ()),
            "propose" => HostConfig::from_lookup(lookup)
                .and_then(|_| ProviderConfig::from_lookup(lookup))
                .map(|_| ()),
            "apply" => HostConfig::from_lookup(lookup).map(|_| ()),
            _ => Ok(()),
        };
        if let Err(error) = config {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    }

    let original_args: Vec<OsString> = std::iter::once(OsString::from(command))
        .chain(args.into_iter().flatten().cloned())
        .collect();
    crate::original::run(&original_args)
}
