use std::{env, ffi::OsString, process::ExitCode};

use clap::ArgMatches;
use git_host_rs::port::repository_path;
use settings_rs::port::{HostConfig, ProviderConfig};

pub fn run(command: &str, matches: &ArgMatches) -> ExitCode {
    let args: Vec<OsString> = matches
        .get_many::<OsString>("args")
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let lookup = |key: &str| env::var(key).ok();
    let result = if args.is_empty() {
        HostConfig::from_lookup(lookup)
            .and_then(|_| ProviderConfig::from_lookup(lookup))
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else if let [flag, name] = args.as_slice()
        && flag == "--repo"
        && let Some(name) = name.to_str()
        && !name.starts_with('-')
        && !name.is_empty()
    {
        HostConfig::from_lookup(lookup)
            .and_then(|_| ProviderConfig::from_lookup(lookup))
            .map_err(|error| error.to_string())
            .and_then(|_| {
                repository_path(name)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
    } else {
        Ok(())
    };
    if let Err(error) = result {
        eprintln!("Error: {error}");
        return ExitCode::FAILURE;
    }
    let argv: Vec<OsString> = std::iter::once(OsString::from(command))
        .chain(args)
        .collect();
    crate::original::run(&argv)
}
