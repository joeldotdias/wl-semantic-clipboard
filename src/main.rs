use anyhow::Result;

mod store;
mod transfer;
mod wayland;

fn main() -> Result<()> {
    wayland::watch()
}
