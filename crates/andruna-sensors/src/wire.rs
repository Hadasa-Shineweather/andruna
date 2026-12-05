//! The sensor messages between the system server and sysd (ADR 0167),
//! carried as bytes by the broker channel (`Call::Sensor`,
//! `Reply::Sensor`), as the Bluetooth ones are. The system server's codec
//! is `java/services/.../SensorWire.java`; `tests/golden/v1-sensors.txt`
//! holds the same messages for both.
//!
//! Little endian; a string is `u16` length and UTF-8. A request is its op
//! (`u8`) and fields; a response is `status: i32` (0, or a negative errno:
//! `-ENODEV` for a sensor this PC does not have, `-EINVAL` for an unknown
//! connection, `-EIO` for a failure of Windows), then the op's fields
//! when the status is 0.
//!
//! ```text
//! 1 List                                   -> u32 n, n x SensorInfo
//! 2 Open    u32 conn                       -> u64 handle (the app's end
//!                                             of the event channel, in
//!                                             the system server)
//! 3 Enable  u32 conn, i32 sensor, u32 period_us, u32 latency_us
//! 4 Disable u32 conn, i32 sensor
//! 5 Flush   u32 conn
//! 6 Close   u32 conn
//! 7 Active  u32 conn, u8 active
//!
//! SensorInfo: i32 handle, i32 type, str name, str vendor, i32 version,
//!             f32 max_range, f32 resolution, f32 power_ma,
//!             i32 min_delay_us, i32 max_delay_us, u32 fifo_max,
//!             u32 flags, str permission
//! ```

use crate::host::SensorInfo;

pub const OP_LIST: u8 = 1;
pub const OP_OPEN: u8 = 2;
pub const OP_ENABLE: u8 = 3;
pub const OP_DISABLE: u8 = 4;
pub const OP_FLUSH: u8 = 5;
pub const OP_CLOSE: u8 = 6;
pub const OP_ACTIVE: u8 = 7;

pub const ENODEV: i32 = -19;
pub const EINVAL: i32 = -22;
pub const EIO: i32 = -5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    List,
    /// A new connection `conn` (the system server's number) and its event
    /// channel.
    Open {
        conn: u32,
    },
    Enable {
        conn: u32,
        sensor: i32,
        period_us: u32,
        latency_us: u32,
    },
    Disable {
        conn: u32,
        sensor: i32,
    },
    /// A flush-complete event for each sensor the connection has enabled.
    Flush {
        conn: u32,
    },
    Close {
        conn: u32,
    },
    /// Whether the connection's app may get events now (Android stops
    /// them for an app in the background).
    Active {
        conn: u32,
        active: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Response {
    /// A failure (< 0), or success without fields.
    Status(i32),
    Sensors(Vec<SensorInfo>),
    Opened {
        handle: u64,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Malformed;

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn str(&mut self, s: &str) -> &mut Self {
        let b = s.as_bytes();
        let n = b.len().min(u16::MAX as usize);
        self.0.extend_from_slice(&(n as u16).to_le_bytes());
        self.0.extend_from_slice(&b[..n]);
        self
    }
}

struct R<'a>(&'a [u8]);

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], Malformed> {
        if self.0.len() < n {
            return Err(Malformed);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8, Malformed> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, Malformed> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, Malformed> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, Malformed> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, Malformed> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn str(&mut self) -> Result<String, Malformed> {
        let n = u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| Malformed)
    }
    fn end(&self) -> Result<(), Malformed> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Malformed)
        }
    }
}

impl Request {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        match self {
            Request::List => {
                w.u8(OP_LIST);
            }
            Request::Open { conn } => {
                w.u8(OP_OPEN).u32(*conn);
            }
            Request::Enable {
                conn,
                sensor,
                period_us,
                latency_us,
            } => {
                w.u8(OP_ENABLE)
                    .u32(*conn)
                    .i32(*sensor)
                    .u32(*period_us)
                    .u32(*latency_us);
            }
            Request::Disable { conn, sensor } => {
                w.u8(OP_DISABLE).u32(*conn).i32(*sensor);
            }
            Request::Flush { conn } => {
                w.u8(OP_FLUSH).u32(*conn);
            }
            Request::Close { conn } => {
                w.u8(OP_CLOSE).u32(*conn);
            }
            Request::Active { conn, active } => {
                w.u8(OP_ACTIVE).u32(*conn).u8(u8::from(*active));
            }
        }
        w.0
    }

    pub fn decode(b: &[u8]) -> Result<Request, Malformed> {
        let mut r = R(b);
        let req = match r.u8()? {
            OP_LIST => Request::List,
            OP_OPEN => Request::Open { conn: r.u32()? },
            OP_ENABLE => Request::Enable {
                conn: r.u32()?,
                sensor: r.i32()?,
                period_us: r.u32()?,
                latency_us: r.u32()?,
            },
            OP_DISABLE => Request::Disable {
                conn: r.u32()?,
                sensor: r.i32()?,
            },
            OP_FLUSH => Request::Flush { conn: r.u32()? },
            OP_CLOSE => Request::Close { conn: r.u32()? },
            OP_ACTIVE => Request::Active {
                conn: r.u32()?,
                active: r.u8()? != 0,
            },
            _ => return Err(Malformed),
        };
        r.end()?;
        Ok(req)
    }
}

impl Response {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        match self {
            Response::Status(s) => {
                w.i32(*s);
            }
            Response::Sensors(list) => {
                w.i32(0).u32(list.len() as u32);
                for s in list {
                    w.i32(s.handle)
                        .i32(s.kind)
                        .str(&s.name)
                        .str(&s.vendor)
                        .i32(s.version)
                        .f32(s.max_range)
                        .f32(s.resolution)
                        .f32(s.power_ma)
                        .i32(s.min_delay_us)
                        .i32(s.max_delay_us)
                        .u32(s.fifo_max)
                        .u32(s.flags)
                        .str(&s.permission);
                }
            }
            Response::Opened { handle } => {
                w.i32(0).u64(*handle);
            }
        }
        w.0
    }

    /// The response to `request`.
    pub fn decode(request: &Request, b: &[u8]) -> Result<Response, Malformed> {
        let mut r = R(b);
        let status = r.i32()?;
        if status != 0 {
            r.end()?;
            return Ok(Response::Status(status));
        }
        let resp = match request {
            Request::List => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n.min(64));
                for _ in 0..n {
                    v.push(SensorInfo {
                        handle: r.i32()?,
                        kind: r.i32()?,
                        name: r.str()?,
                        vendor: r.str()?,
                        version: r.i32()?,
                        max_range: r.f32()?,
                        resolution: r.f32()?,
                        power_ma: r.f32()?,
                        min_delay_us: r.i32()?,
                        max_delay_us: r.i32()?,
                        fifo_max: r.u32()?,
                        flags: r.u32()?,
                        permission: r.str()?,
                    });
                }
                Response::Sensors(v)
            }
            Request::Open { .. } => Response::Opened { handle: r.u64()? },
            _ => Response::Status(0),
        };
        r.end()?;
        Ok(resp)
    }
}

/// The golden messages (`tests/golden/v1-sensors.txt`), by name.
pub fn golden() -> Vec<(&'static str, Vec<u8>)> {
    let accel = SensorInfo {
        handle: 1,
        kind: 1,
        name: "Accelerometer".into(),
        vendor: "Windows".into(),
        version: 1,
        max_range: 78.4532,
        resolution: 0.0024,
        power_ma: 0.0,
        min_delay_us: 5000,
        max_delay_us: 1_000_000,
        fifo_max: 512,
        flags: 0,
        permission: String::new(),
    };
    let steps = SensorInfo {
        handle: 19,
        kind: 19,
        name: "Step counter".into(),
        vendor: "Windows".into(),
        version: 1,
        max_range: 1.0e9,
        resolution: 1.0,
        power_ma: 0.0,
        min_delay_us: 0,
        max_delay_us: 0,
        fifo_max: 0,
        flags: 2,
        permission: "android.permission.ACTIVITY_RECOGNITION".into(),
    };
    vec![
        ("request.list", Request::List.encode()),
        ("request.open", Request::Open { conn: 7 }.encode()),
        (
            "request.enable",
            Request::Enable {
                conn: 7,
                sensor: 1,
                period_us: 20_000,
                latency_us: 100_000,
            }
            .encode(),
        ),
        (
            "request.disable",
            Request::Disable { conn: 7, sensor: 1 }.encode(),
        ),
        ("request.flush", Request::Flush { conn: 7 }.encode()),
        ("request.close", Request::Close { conn: 7 }.encode()),
        (
            "request.active",
            Request::Active {
                conn: 7,
                active: false,
            }
            .encode(),
        ),
        ("response.status", Response::Status(ENODEV).encode()),
        ("response.ok", Response::Status(0).encode()),
        (
            "response.sensors",
            Response::Sensors(vec![accel, steps]).encode(),
        ),
        (
            "response.opened",
            Response::Opened { handle: 0x1a4 }.encode(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip() {
        for (name, b) in golden() {
            if name.starts_with("request.") {
                assert_eq!(Request::decode(&b).unwrap().encode(), b, "{name}");
            }
        }
        assert_eq!(Request::decode(&[9]), Err(Malformed));
        assert_eq!(Request::decode(&[OP_OPEN, 1]), Err(Malformed));
    }

    #[test]
    fn responses_round_trip() {
        let g: std::collections::HashMap<_, _> = golden().into_iter().collect();
        let r = Response::decode(&Request::List, &g["response.sensors"]).unwrap();
        let Response::Sensors(v) = &r else {
            panic!("{r:?}")
        };
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].permission, "android.permission.ACTIVITY_RECOGNITION");
        assert_eq!(r.encode(), g["response.sensors"]);
        assert_eq!(
            Response::decode(&Request::List, &g["response.status"]).unwrap(),
            Response::Status(ENODEV)
        );
        assert_eq!(
            Response::decode(&Request::Open { conn: 1 }, &g["response.opened"]).unwrap(),
            Response::Opened { handle: 0x1a4 }
        );
    }
}
