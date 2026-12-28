# wl-semantic-clipboard

(attempts to be) a wayland clipboard manager with semantic search

## Install
Clone the repo and run
- `cargo install --path .`
- `cp ./contrib/wlsc.service ~/.config/systemd/user/`

This runs `wlsc daemon`

## Usage
- `wlsc daemon` keeps watching for clipboard changes
- `wlsc list` lists all the clipboard entries
- `wlsc copy <id>` puts a past entry onto clipboard. Run with `--foreground` to avoid forking


### Note
Sqlite is compiled into the binary so it isn't really a requirement but if you have it, you can toy around with the db at `$XDG_DATA_HOME/wl-semantic-clipboard/history.db`
