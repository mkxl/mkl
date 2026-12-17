use anyhow::Error as AnyhowError;
use camino::{Utf8Path, Utf8PathBuf};
use clap::{Args, Parser, Subcommand};
use mkutils::Utils;
use std::{
    fs,
    io::{self, Write},
};

#[derive(Args)]
struct ToJson {
    /// Input `.mkl` file (reads stdin if omitted or `-`).
    file: Option<Utf8PathBuf>,

    /// Emit compact single-line JSON instead of pretty-printed JSON.
    #[arg(long)]
    compact: bool,
}

#[derive(Args)]
struct Check {
    /// Input `.mkl` files to validate (reads stdin if omitted).
    files: Vec<Utf8PathBuf>,
}

#[derive(Args)]
struct Fmt {
    /// Input `.mkl` file (reads stdin if omitted or `-`).
    file: Option<Utf8PathBuf>,

    /// Rewrite the input file in place.
    #[arg(short, long, conflicts_with = "check")]
    write: bool,

    /// Exit with a non-zero status if the input is not canonically formatted.
    #[arg(long)]
    check: bool,
}

#[derive(Subcommand)]
enum CliCommand {
    /// Parse `.mkl` and print JSON.
    ToJson(ToJson),
    /// Validate `.mkl` syntax and merging rules.
    Check(Check),
    /// Format `.mkl` into canonical syntax.
    Fmt(Fmt),
}

#[derive(Parser)]
#[command(
    name = "mkl",
    version,
    about = "Parser and formatter for the MKL configuration language."
)]
pub struct CliArgs {
    #[command(subcommand)]
    command: CliCommand,
}

impl CliArgs {
    pub fn run(&self) -> Result<(), AnyhowError> {
        match &self.command {
            CliCommand::ToJson(args) => run_to_json(args),
            CliCommand::Check(args) => run_check(args),
            CliCommand::Fmt(args) => run_fmt(args),
        }
    }
}

fn read_input(file: Option<&Utf8Path>) -> Result<(Option<String>, String), AnyhowError> {
    match file {
        Some(path) if path.as_str() != "-" => {
            let content = path
                .open()
                .context_path("failed to open input file", path)?
                .read_into_string()
                .context_path("failed to read input file", path)?;

            (path.as_str().to_owned().some(), content).ok()
        }
        _ => {
            let content = io::stdin().read_into_string()?;

            (None, content).ok()
        }
    }
}

fn parse_with_diagnostics(source_name: Option<&str>, source: &str) -> Result<serde_mkl::Value, AnyhowError> {
    match serde_mkl::parse_str(source) {
        Ok(value) => value.ok(),
        Err(error) => error.render_with_source(source_name, source).anyhow_msg_error().err(),
    }
}

fn run_to_json(args: &ToJson) -> Result<(), AnyhowError> {
    let (source_name, source) = read_input(args.file.as_deref())?;
    let value = parse_with_diagnostics(source_name.as_deref(), source.as_str())?;
    let json = value.to_json()?;

    if args.compact {
        serde_json::to_string(&json)?.println();
    } else {
        serde_json::to_string_pretty(&json)?.println();
    }

    ().ok()
}

fn run_check(args: &Check) -> Result<(), AnyhowError> {
    if args.files.is_empty() {
        let (source_name, source) = read_input(None)?;
        parse_with_diagnostics(source_name.as_deref(), source.as_str())?;
        return ().ok();
    }

    let mut failures = Vec::new();

    for path in &args.files {
        let (source_name, source) = read_input(path.as_utf8_path().some())?;
        if let Err(error) = parse_with_diagnostics(source_name.as_deref(), source.as_str()) {
            error.to_string().push_to(failures.ref_mut());
        }
    }

    if failures.is_empty() {
        ().ok()
    } else {
        failures.join("\n\n").anyhow_msg_error().err()
    }
}

fn run_fmt(args: &Fmt) -> Result<(), AnyhowError> {
    let (source_name, source) = read_input(args.file.as_deref())?;
    let value = parse_with_diagnostics(source_name.as_deref(), source.as_str())?;
    let formatted = serde_mkl::format_value(value.ref_immut());

    if args.check {
        let normalized = source.replace("\r\n", "\n");
        if normalized != formatted {
            let label = source_name.as_deref().unwrap_or("<stdin>");
            anyhow::bail!("{label} is not canonically formatted");
        }
        return ().ok();
    }

    if args.write {
        let path = args
            .file
            .as_deref()
            .filter(|path| path.as_str() != "-")
            .ok_or_else(|| "--write requires a file path (not stdin)".anyhow_msg_error())?;

        fs::write(path, formatted.as_bytes()).context_path("failed to write formatted file", path)?;
        return ().ok();
    }

    io::stdout().write_all(formatted.as_bytes())?;

    ().ok()
}
