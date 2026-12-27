use anyhow::Result;

mod transfer;
mod wayland;

fn main() -> Result<()> {
    wayland::watch()
}
