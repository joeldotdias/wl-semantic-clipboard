use std::io::{self, Write};

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::store::Store;

mod store;
mod transfer;
mod wayland;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Watch the clipboard and save history
    Daemon,

    /// Show saved entries
    List {
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: u32,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Daemon => wayland::watch(),
        Command::List { limit } => list(limit),
    }
}

fn list(limit: u32) -> Result<()> {
    let mut out = io::stdout().lock();

    for entry in Store::open()?.list(limit)? {
        let preview = match &entry.text_prefix {
            Some(text) => preview(text),
            None => format!("[{}, {} bytes]", entry.mime, entry.len),
        };

        writeln!(out, "{}\t{preview}", entry.id)?;
    }

    Ok(())
}

fn preview(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect()
}
