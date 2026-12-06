use anyhow::{Context, Result};
use clap::Parser;
use cli::Cli;
use katok::{
    config::KatokConfig,
    paths::{default_data_dir, ensure_private_dir},
};

mod cli;
mod commands;
mod support;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = KatokConfig::load(cli.config.as_deref()).context("load config")?;
    let data_dir = match cli.data_dir {
        Some(path) => path,
        None => default_data_dir().context("resolve default data directory")?,
    };
    ensure_private_dir(&data_dir).context("create private data directory")?;
    let archive_path = data_dir.join("archive.sqlite3");
    let semantic_dir = katok::paths::resolve_inside_data_dir(&data_dir, &config.semantic_dir)
        .context("semantic_dir must stay inside the data directory")?;

    commands::run(cli.command, config, data_dir, archive_path, semantic_dir)
}
