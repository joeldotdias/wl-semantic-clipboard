use std::{
    collections::HashMap,
    fs::File,
    io::Write,
    sync::Arc,
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

use crate::transfer::MimeData;

const TEXT_ALIASES: [&str; 3] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"];

struct State {
    contents: HashMap<String, Arc<[u8]>>,
    writers: Vec<JoinHandle<()>>,
    done: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ExtDataControlManagerV1);
delegate_noop!(State: ZwlrDataControlManagerV1);
delegate_noop!(State: ignore ExtDataControlOfferV1);
delegate_noop!(State: ignore ZwlrDataControlOfferV1);

macro_rules! impl_serve {
    ($device_mod:ident, $device:ident, $offer:ident, $source_mod:ident, $source:ident) => {
        impl Dispatch<$device, ()> for State {
            fn event(
                state: &mut Self,
                _: &$device,
                event: $device_mod::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $device_mod::Event::Selection { id: Some(offer) }
                    | $device_mod::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
                    $device_mod::Event::Finished => state.done = true,
                    _ => {}
                }
            }

            event_created_child!(State, $device, [
                $device_mod::EVT_DATA_OFFER_OPCODE => ($offer, ())
            ]);
        }

        impl Dispatch<$source, ()> for State {
            fn event(
                state: &mut Self,
                _: &$source,
                event: $source_mod::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $source_mod::Event::Send { mime_type, fd } => {
                        if let Some(bytes) = state.contents.get(&mime_type).cloned() {
                            state.writers.push(thread::spawn(move || {
                                if let Err(err) = File::from(fd).write_all(&bytes) {
                                    eprintln!("failed to send {mime_type}: {err}");
                                }
                            }));
                        }
                    }
                    $source_mod::Event::Cancelled => state.done = true,
                    _ => {}
                }
            }
        }
    };
}

impl_serve!(
    ext_data_control_device_v1,
    ExtDataControlDeviceV1,
    ExtDataControlOfferV1,
    ext_data_control_source_v1,
    ExtDataControlSourceV1
);

impl_serve!(
    zwlr_data_control_device_v1,
    ZwlrDataControlDeviceV1,
    ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1,
    ZwlrDataControlSourceV1
);

pub fn serve(entry: Vec<MimeData>) -> Result<()> {
    let mut contents: HashMap<String, Arc<[u8]>> = entry
        .into_iter()
        .map(|data| (data.mime, data.bytes.into()))
        .collect();

    let text = TEXT_ALIASES
        .iter()
        .find_map(|&mime| contents.get(mime).cloned());
    if let Some(text) = text {
        for mime in TEXT_ALIASES {
            contents
                .entry(mime.to_owned())
                .or_insert_with(|| text.clone());
        }
    }

    let conn = Connection::connect_to_env().context("couldn't connect to wayland")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=1, ())?;

    macro_rules! set_selection {
        ($manager:ident) => {{
            let source = $manager.create_data_source(&qh, ());
            for mime in contents.keys() {
                source.offer(mime.clone());
            }
            $manager
                .get_data_device(&seat, &qh, ())
                .set_selection(Some(&source));
        }};
    }

    if let Ok(manager) = globals.bind::<ExtDataControlManagerV1, _, _>(&qh, 1..=1, ()) {
        set_selection!(manager);
    } else {
        let manager = globals
            .bind::<ZwlrDataControlManagerV1, _, _>(&qh, 1..=1, ())
            .context("compositor supports no data-control protocol")?;
        set_selection!(manager);
    }

    let mut state = State {
        contents,
        writers: Vec::new(),
        done: false,
    };

    while !state.done {
        queue.blocking_dispatch(&mut state)?;
    }

    for writer in state.writers {
        if writer.join().is_err() {
            eprintln!("writer thread panicked");
        }
    }

    Ok(())
}
