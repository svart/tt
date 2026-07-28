mod cli;
mod config;
mod logging;
mod output;
mod task;
mod todoist;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command};
use std::ffi::OsString;
use std::process::ExitCode;

pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    logging::init();
    match try_run(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: impl IntoIterator<Item = OsString>) -> Result<ExitCode> {
    let cli = Cli::parse_from(args);
    let config = config::ResolvedConfig::load()?;
    let output = output::OutputContext::new(cli.output_format);
    match cli.command {
        Command::Task(args) => task::run(&config, &output, args),
        Command::Info => {
            config::print_info(&config, &output)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
