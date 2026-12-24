use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Turn a folder of Markdown files into a website.
#[derive(Parser)]
#[command(version)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build the website once.
    Build {
        /// Folder with Markdown files.
        src: PathBuf,
        /// Output folder [default: <SRC>/_site]
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Build, preview in the browser, and rebuild on every change.
    Serve {
        /// Folder with Markdown files.
        src: PathBuf,
        /// Output folder [default: <SRC>/_site]
        #[arg(long)]
        out: Option<PathBuf>,
        /// Port on 127.0.0.1 (0 picks a free one).
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
}

fn main() -> ExitCode {
    let result = match Args::parse().command {
        Command::Build { src, out } => {
            let out = out.unwrap_or_else(|| src.join("_site"));
            lembar::build(&src, &out).map(|pages| {
                println!("Built {pages} page(s) into {}", out.display());
            })
        }
        Command::Serve { src, out, port } => {
            let out = out.unwrap_or_else(|| src.join("_site"));
            lembar::serve::serve(&src, &out, port)
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lembar: {e}");
            ExitCode::FAILURE
        }
    }
}
