use std::sync::{Mutex, mpsc};

use anyhow::{Context, Result};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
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

use crate::{
    store::Store,
    transfer::{self, Transfer},
};

type MimeTypes = Mutex<Vec<String>>;

const SUPPORTED_FOR_NOW: [&[&str]; 4] = [
    &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"],
    &["text/html"],
    &["text/uri-list"],
    &["image/png", "image/jpeg", "image/webp", "image/gif"],
];

pub enum DataControlManager {
    Ext(ExtDataControlManagerV1),
    Wlr(ZwlrDataControlManagerV1),
}

pub struct Session<S> {
    pub queue: EventQueue<S>,
    pub seat: WlSeat,
    pub manager: DataControlManager,
}

pub fn connect<S>() -> Result<Session<S>>
where
    S: Dispatch<wl_registry::WlRegistry, GlobalListContents>
        + Dispatch<WlSeat, ()>
        + Dispatch<ExtDataControlManagerV1, ()>
        + Dispatch<ZwlrDataControlManagerV1, ()>
        + 'static,
{
    let conn = Connection::connect_to_env().context("couldn't connect to wayland")?;
    let (globals, queue) = registry_queue_init::<S>(&conn)?;
    let qh = queue.handle();
    let seat = globals
        .bind(&qh, 1..=1, ())
        .context("couldn't bind to wl_seat")?;

    let manager = if let Ok(manager) = globals.bind(&qh, 1..=1, ()) {
        DataControlManager::Ext(manager)
    } else {
        let manager = globals
            .bind(&qh, 1..=1, ())
            .context("compositor supports on data-control protocl")?;
        DataControlManager::Wlr(manager)
    };

    Ok(Session {
        queue,
        seat,
        manager,
    })
}

struct State {
    collector: mpsc::Sender<Vec<Transfer>>,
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

// macros are fun
macro_rules! impl_data_control {
    ($device_mod:ident, $device:ident, $offer_mod:ident, $offer:ident) => {
        impl Dispatch<$device, ()> for State {
            fn event(
                state: &mut Self,
                device: &$device,
                event: $device_mod::Event,
                _: &(),
                conn: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $device_mod::Event::Selection { id: Some(offer) } => {
                        let transfers: Vec<_> = pick_mime_types(&offer)
                            .into_iter()
                            .filter_map(|mime| {
                                match transfer::start_transfer(conn, |fd| offer.receive(mime.clone(), fd)) {
                                    Ok(reader) => Some(Transfer { mime, reader }),
                                    Err(err) => {
                                        eprintln!("couldn't request {mime}: {err:#}");
                                        None
                                    }
                                }
                            })
                            .collect();

                        offer.destroy();

                        if !transfers.is_empty() && state.collector.send(transfers).is_err() {
                            eprintln!("collector thread stopped");
                            state.finished = true;
                        }
                    }
                    $device_mod::Event::Selection { id: None } => println!("clipboard cleared"),
                    // tis not tracked but the offer still has to be freed.
                    $device_mod::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
                    $device_mod::Event::Finished => {
                        device.destroy();
                        state.finished = true;
                    }
                    _ => {}
                }
            }

            event_created_child!(State, $device, [
                $device_mod::EVT_DATA_OFFER_OPCODE => ($offer, MimeTypes::default())
            ]);
        }

        impl Dispatch<$offer, MimeTypes> for State {
            fn event(
                _: &mut Self,
                _: &$offer,
                event: $offer_mod::Event,
                mime_types: &MimeTypes,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let $offer_mod::Event::Offer { mime_type } = event {
                    mime_types.lock().unwrap().push(mime_type);
                }
            }
        }
    };
}

impl_data_control!(
    ext_data_control_device_v1,
    ExtDataControlDeviceV1,
    ext_data_control_offer_v1,
    ExtDataControlOfferV1
);

impl_data_control!(
    zwlr_data_control_device_v1,
    ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1,
    ZwlrDataControlOfferV1
);

fn pick_mime_types(offer: &impl Proxy) -> Vec<String> {
    let Some(data) = offer.data::<MimeTypes>() else {
        return Vec::new();
    };
    let offered = data.lock().unwrap();

    SUPPORTED_FOR_NOW
        .iter()
        .filter_map(|group| {
            group
                .iter()
                .find(|&&wanted| offered.iter().any(|mime| mime == wanted))
        })
        .map(|&mime| mime.to_owned())
        .collect()
}

pub fn watch() -> Result<()> {
    let Session {
        mut queue,
        seat,
        manager,
    } = connect::<State>()?;
    let qh = queue.handle();

    match manager {
        DataControlManager::Ext(manager) => {
            manager.get_data_device(&seat, &qh, ());
        }
        DataControlManager::Wlr(manager) => {
            manager.get_data_device(&seat, &qh, ());
        }
    }

    let mut state = State {
        collector: transfer::spawn_collector(Store::open()?),
        finished: false,
    };

    while !state.finished {
        queue.blocking_dispatch(&mut state)?;
    }

    Ok(())
}
