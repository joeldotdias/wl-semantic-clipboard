use std::{
    io::{self, Read},
    os::fd::{AsFd, BorrowedFd},
    sync::Mutex,
};

use anyhow::{Context, Result};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
};

type MimeTypes = Mutex<Vec<String>>;

const PREFERRED: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "image/png",
];

#[derive(Default)]
struct State {
    finished: bool,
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

// might look into putting these in a macro everything in these two impls
// is basically the same

impl Dispatch<ExtDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        device: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::Selection { id: Some(offer) } => {
                if let Some(mime) = pick_mime_type(&offer) {
                    match read_offer(conn, |fd| offer.receive(mime.clone(), fd)) {
                        Ok(bytes) => println!("{mime}: {} bytes", bytes.len()),
                        Err(error) => eprintln!("couldn't read {mime}: {error:#}"),
                    }
                }
                offer.destroy();
            }
            ext_data_control_device_v1::Event::Selection { id: None } => {
                println!("clipboard cleared")
            }

            // tis not tracked but the offer still has to be freed.
            ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy()
            }
            ext_data_control_device_v1::Event::Finished => {
                device.destroy();
                state.finished = true;
            }
            _ => {}
        }
    }

    event_created_child!(State, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, MimeTypes::default())
    ]);
}

impl Dispatch<ExtDataControlOfferV1, MimeTypes> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        mime_types: &MimeTypes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event {
            mime_types.lock().unwrap().push(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        device: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_device_v1::Event::Selection { id: Some(offer) } => {
                if let Some(mime) = pick_mime_type(&offer) {
                    match read_offer(conn, |fd| offer.receive(mime.clone(), fd)) {
                        Ok(bytes) => println!("{mime}: {} bytes", bytes.len()),
                        Err(error) => eprintln!("couldn't read {mime}: {error:#}"),
                    }
                }
                offer.destroy();
            }
            zwlr_data_control_device_v1::Event::Selection { id: None } => {
                println!("clipboard cleared")
            }

            zwlr_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy()
            }
            zwlr_data_control_device_v1::Event::Finished => {
                device.destroy();
                state.finished = true;
            }
            _ => {}
        }
    }

    event_created_child!(State, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, MimeTypes::default())
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, MimeTypes> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        mime_types: &MimeTypes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            mime_types.lock().unwrap().push(mime_type);
        }
    }
}

fn pick_mime_type(offer: &impl Proxy) -> Option<String> {
    let offered = offer.data::<MimeTypes>()?.lock().unwrap();
    PREFERRED
        .iter()
        .find(|&&wanted| offered.iter().any(|mime| mime == wanted))
        .map(|&mime| mime.to_owned())
}

fn read_offer(conn: &Connection, request: impl FnOnce(BorrowedFd<'_>)) -> Result<Vec<u8>> {
    let (mut reader, writer) = io::pipe()?;
    request(writer.as_fd());
    conn.flush()?;
    drop(writer);

    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn watch() -> Result<()> {
    let conn = Connection::connect_to_env().context("couldn't connect to wayland")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();

    let seat: WlSeat = globals
        .bind(&qh, 1..=1, ())
        .context("failed to bind wl_seat")?;

    if let Ok(manager) = globals.bind::<ExtDataControlManagerV1, _, _>(&qh, 1..=1, ()) {
        manager.get_data_device(&seat, &qh, ());
    } else {
        let manager = globals
            .bind::<ZwlrDataControlManagerV1, _, _>(&qh, 1..=1, ())
            .context("compositor supports no data-control protocol")?;
        manager.get_data_device(&seat, &qh, ());
    }

    let mut state = State::default();
    while !state.finished {
        queue.blocking_dispatch(&mut state)?;
    }

    Ok(())
}
