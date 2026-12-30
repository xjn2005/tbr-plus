use anyhow::Result;
use clap::Parser;
use tbr_plus::{LaunchOptions, run};

#[derive(Parser)]
#[clap(author, version, about, long_about = None)]
struct Cli {
    /// Accepted for compatibility with earlier launches.
    #[arg(short, long, hide = true)]
    terminal: bool,
    filename: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    run(LaunchOptions {
        terminal: true,
        filename: cli.filename,
    })
}
