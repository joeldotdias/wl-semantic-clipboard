use std::{
    io::{self, Read},
    os::fd::{AsFd, BorrowedFd},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Result, ensure};
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::Timespec,
};
use wayland_client::Connection;

use crate::store::Store;

const MAX_BYTES: usize = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct Transfer {
    pub mime: String,
    pub reader: io::PipeReader,
}

pub struct MimeData {
    pub mime: String,
    pub bytes: Vec<u8>,
}

pub fn start_transfer(
    conn: &Connection,
    request: impl FnOnce(BorrowedFd<'_>),
) -> Result<io::PipeReader> {
    let (reader, writer) = io::pipe()?;
    request(writer.as_fd());
    conn.flush()?;

    Ok(reader)
}

pub fn spawn_collector(mut store: Store) -> mpsc::Sender<Vec<Transfer>> {
    let (tx, rx) = mpsc::channel::<Vec<Transfer>>();

    thread::spawn(move || {
        for transfers in rx {
            let entry = collect(transfers);
            if !entry.is_empty()
                && let Err(err) = store.save(&entry)
            {
                eprintln!("couldn't save entry: {err:#}");
            }
        }
    });

    tx
}

fn collect(transfers: Vec<Transfer>) -> Vec<MimeData> {
    thread::scope(|scope| {
        let readers: Vec<_> = transfers
            .into_iter()
            .map(|transfer| scope.spawn(move || read(transfer)))
            .collect();

        readers
            .into_iter()
            .filter_map(|reader| reader.join().expect("reader thread panicked"))
            .collect()
    })
}

fn read(Transfer { mime, reader }: Transfer) -> Option<MimeData> {
    match read_limited(reader) {
        Ok(bytes) => Some(MimeData { mime, bytes }),
        Err(err) => {
            eprintln!("couldn't read {mime}: {err:#}");
            None
        }
    }
}

fn read_limited(mut reader: io::PipeReader) -> Result<Vec<u8>> {
    let deadline = Instant::now() + TIMEOUT;
    let mut buf = Vec::new();
    let mut chunk = [0; 8192];

    loop {
        let remaining = Timespec::try_from(deadline.saturating_duration_since(Instant::now()))?;
        let mut fds = [PollFd::new(&reader, PollFlags::IN)];
        ensure!(poll(&mut fds, Some(&remaining))? > 0, "timed out");

        let len = reader.read(&mut chunk)?;
        if len == 0 {
            return Ok(buf);
        }

        buf.extend_from_slice(&chunk[..len]);
        ensure!(buf.len() <= MAX_BYTES, "larger then {MAX_BYTES} bytes");
    }
}

/* fn read(Transfer { mime, reader }: Transfer) -> Option<MimeData> {
    let mut buf = Vec::new();

    match reader.take(MAX_BYTES + 1).read_to_end(&mut buf) {
        Ok(_) if buf.len() as u64 > MAX_BYTES => eprintln!("{mime}: too large, skipped"),
        Ok(_) => return Some(MimeData { mime, bytes: buf }),
        Err(err) => eprintln!("couldn't read {mime}: {err}"),
    }

    None
} */
