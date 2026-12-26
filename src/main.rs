use anyhow::Result;

mod wayland;

fn main() -> Result<()> {
    wayland::watch()
}
