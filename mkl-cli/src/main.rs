mod cli_args;

use crate::cli_args::CliArgs;
use anyhow::Error as AnyhowError;
use clap::Parser;

fn main() -> Result<(), AnyhowError> {
    CliArgs::parse().run()
}
