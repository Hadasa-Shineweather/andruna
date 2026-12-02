//! sysd's Bluetooth service (ADR 0135): answers the system server's
//! [`wire::Request`]s on the radio and sends [`wire::Event`]s.
//!
//! One LE scan runs while the system server has any scanner (it filters
//! and dispatches the advertisements to apps); GATT connections are the
//! system server's, numbered by it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Devices::Bluetooth::BluetoothAdapter;
use windows::Devices::Radios::{Radio, RadioState};
use windows::Foundation::TypedEventHandler;

use crate::gatt::{self, Client};
use crate::wire::{
    self, BondedDevice, Event, Request, Response, WireCharacteristic, WireDescriptor, WireService,
};
use crate::{Scanner, adapter, bonded};

const ENODEV: i32 = -19;
const ENOTCONN: i32 = -107;
const EIO: i32 = -5;
const EINVAL: i32 = -22;

type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

pub struct Service {
    sink: Sink,
    scanner: Mutex<Option<Scanner>>,
    clients: Mutex<HashMap<u32, Arc<Client>>>,
    /// The radio whose state changes are watched, and the token.
    radio: Mutex<Option<(Radio, i64)>>,
}

/// The name other devices see: the PC's name.
fn local_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Andruna".into())
}

impl Service {
    /// `sink` gets each event's bytes (the broker's `Notice::Bluetooth`).
    pub fn new(sink: impl Fn(Vec<u8>) + Send + Sync + 'static) -> Arc<Service> {
        Arc::new(Service {
            sink: Arc::new(sink),
            scanner: Mutex::new(None),
            clients: Mutex::default(),
            radio: Mutex::new(None),
        })
    }

    /// Watches the radio's state (once): [`Event::Adapter`] on changes.
    fn watch_radio(&self) {
        let mut g = self.radio.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some() {
            return;
        }
        let Ok(Ok(a)) = BluetoothAdapter::GetDefaultAsync().map(|o| o.join()) else {
            return;
        };
        let Ok(Ok(radio)) = a.GetRadioAsync().map(|o| o.join()) else {
            return;
        };
        let sink = self.sink.clone();
        if let Ok(token) = radio.StateChanged(&TypedEventHandler::new(
            move |r: windows::core::Ref<Radio>, _| {
                if let Ok(r) = r.ok() {
                    let state = if r.State()? == RadioState::On {
                        wire::ON
                    } else {
                        wire::OFF
                    };
                    sink(Event::Adapter { state }.encode());
                }
                Ok(())
            },
        )) {
            *g = Some((radio, token));
        }
    }

    /// Answers one request (its bytes); the response's bytes.
    pub fn handle(self: &Arc<Self>, request: &[u8]) -> Vec<u8> {
        let Ok(q) = Request::decode(request) else {
            return Response::Status(EINVAL).encode();
        };
        self.answer(q).encode()
    }

    fn client(&self, conn: u32) -> Result<Arc<Client>, Response> {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&conn)
            .cloned()
            .ok_or(Response::Status(ENOTCONN))
    }

    fn answer(self: &Arc<Self>, q: Request) -> Response {
        match q {
            Request::Info => match adapter() {
                Ok(Some(a)) => {
                    self.watch_radio();
                    Response::Info {
                        state: if a.on { wire::ON } else { wire::OFF },
                        low_energy: a.low_energy,
                        classic: a.classic,
                        max_advertisement_len: a.max_advertisement_len,
                        name: local_name(),
                    }
                }
                Ok(None) => Response::Info {
                    state: wire::ABSENT,
                    low_energy: false,
                    classic: false,
                    max_advertisement_len: 0,
                    name: String::new(),
                },
                Err(_) => Response::Status(EIO),
            },
            Request::Bonded => match bonded() {
                Ok(list) => Response::Bonded(
                    list.into_iter()
                        .map(|b| BondedDevice {
                            address: b.address,
                            name: b.name,
                            low_energy: b.low_energy,
                            class_of_device: b.class_of_device,
                            connected: b.connected,
                        })
                        .collect(),
                ),
                Err(_) => Response::Status(EIO),
            },
            Request::Scan { on } => {
                let mut g = self.scanner.lock().unwrap_or_else(|e| e.into_inner());
                if !on {
                    *g = None;
                    return Response::Status(0);
                }
                if g.is_some() {
                    return Response::Status(0);
                }
                let sink = self.sink.clone();
                match Scanner::start(move |a| {
                    sink(
                        Event::Advertisement {
                            address: a.address,
                            random: a.random,
                            rssi: a.rssi,
                            tx_power: a.tx_power.unwrap_or(i16::MIN),
                            connectable: a.connectable,
                            record: a.record,
                        }
                        .encode(),
                    )
                }) {
                    Ok(s) => {
                        *g = Some(s);
                        Response::Status(0)
                    }
                    Err(_) => Response::Status(match adapter() {
                        Ok(Some(_)) => EIO,
                        _ => ENODEV,
                    }),
                }
            }
            Request::Connect {
                conn,
                address,
                random,
            } => {
                let sink = self.sink.clone();
                let c = Client::connect(address, random, move |e| {
                    let ev = match e {
                        gatt::Event::Connected(connected) => Event::Connection { conn, connected },
                        gatt::Event::Value { handle, value } => Event::Value {
                            conn,
                            handle,
                            value,
                        },
                    };
                    sink(ev.encode());
                });
                match c {
                    Ok(c) => {
                        let c = Arc::new(c);
                        let connected = c.connected();
                        self.clients
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(conn, c);
                        if connected {
                            (self.sink)(Event::Connection { conn, connected }.encode());
                        }
                        Response::Status(0)
                    }
                    Err(_) => Response::Status(ENODEV),
                }
            }
            Request::Disconnect { conn } => {
                let c = self
                    .clients
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&conn);
                match c {
                    Some(c) => {
                        drop(c);
                        (self.sink)(
                            Event::Connection {
                                conn,
                                connected: false,
                            }
                            .encode(),
                        );
                        Response::Status(0)
                    }
                    None => Response::Status(ENOTCONN),
                }
            }
            Request::Discover { conn } => match self.client(conn) {
                Ok(c) => match c.discover() {
                    Ok(services) => Response::Services(
                        services
                            .into_iter()
                            .map(|s| WireService {
                                uuid: s.uuid,
                                handle: s.handle,
                                characteristics: s
                                    .characteristics
                                    .into_iter()
                                    .map(|c| WireCharacteristic {
                                        uuid: c.uuid,
                                        handle: c.handle,
                                        properties: c.properties,
                                        descriptors: c
                                            .descriptors
                                            .into_iter()
                                            .map(|d| WireDescriptor {
                                                uuid: d.uuid,
                                                handle: d.handle,
                                            })
                                            .collect(),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    ),
                    Err(_) => Response::Status(EIO),
                },
                Err(r) => r,
            },
            Request::Read { conn, handle } => match self.client(conn) {
                Ok(c) => match c.read(handle) {
                    Ok((gatt_status, value)) => Response::Read { gatt_status, value },
                    Err(_) => Response::Read {
                        gatt_status: gatt::GATT_FAILURE,
                        value: Vec::new(),
                    },
                },
                Err(r) => r,
            },
            Request::Write {
                conn,
                handle,
                with_response,
                value,
            } => match self.client(conn) {
                Ok(c) => Response::Write {
                    gatt_status: c
                        .write(handle, &value, with_response)
                        .unwrap_or(gatt::GATT_FAILURE),
                },
                Err(r) => r,
            },
            Request::Mtu { conn } => match self.client(conn) {
                Ok(c) => Response::Mtu(c.mtu()),
                Err(r) => r,
            },
        }
    }

    /// Ends everything: the scan and every connection (the system server
    /// ended).
    pub fn reset(&self) {
        *self.scanner.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some((r, t)) = self.radio.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = r.RemoveStateChanged(t);
        }
    }
}
