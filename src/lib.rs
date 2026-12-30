use anyhow::{Result, anyhow};

use config::load_config;
use tbr_core::{book, common, config, container, controller};
mod list;
mod terminal;

const TBR_BOOK_ENV_KEY: &str = "TBR_BOOK";

pub struct LaunchOptions {
    pub terminal: bool,
    pub filename: Option<String>,
}

pub fn run(options: LaunchOptions) -> Result<()> {
    let config_dir = dirs::config_dir()
        .ok_or_else(|| anyhow!("Can not find config dir."))?
        .join(env!("CARGO_PKG_NAME"));
    let cache_dir = dirs::cache_dir()
        .ok_or_else(|| anyhow!("Can not find cache dir."))?
        .join(env!("CARGO_PKG_NAME"));
    let config_file = config_dir.join("tbr.toml");
    let filename = options
        .filename
        .map_or_else(|| std::env::var(TBR_BOOK_ENV_KEY).ok(), Some);
    if !options.terminal {
        anyhow::bail!("The desktop reader is now a separate application. Run pnpm desktop.");
    }
    let (current, configuration) = load_config(filename, config_file, &config_dir, &cache_dir)?;
    terminal::start(current, configuration, config_dir)
}
