//! LE scanning on `BluetoothLEAdvertisementWatcher` (active scanning).
//!
//! Each advertisement goes to the callback with its AD structures as the
//! raw scan record Android's `ScanRecord.parseFromBytes` reads (service
//! UUIDs, manufacturer and service data, the name, flags, TX power). A scan
//! response is delivered merged with the device's last advertisement, as
//! Android's stack delivers them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementType,
    BluetoothLEAdvertisementWatcher, BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::BluetoothAddressType;
use windows::Foundation::TypedEventHandler;

use crate::{Result, bytes_of};

/// One advertisement (or advertisement and scan response).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advertisement {
    pub address: u64,
    /// A random (not public) device address.
    pub random: bool,
    pub rssi: i16,
    pub tx_power: Option<i16>,
    pub connectable: bool,
    /// The AD structures: length, type, data, one after another.
    pub record: Vec<u8>,
}

/// AD structures as bytes: `len, type, data` for each `(type, data)`.
pub fn record_of(sections: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut v = Vec::new();
    for (t, d) in sections {
        if d.len() > 254 {
            continue;
        }
        v.push(d.len() as u8 + 1);
        v.push(*t);
        v.extend_from_slice(d);
    }
    v
}

type Callback = Arc<dyn Fn(Advertisement) + Send + Sync>;
/// The last advertisement's AD structures of each address.
type Last = Mutex<HashMap<u64, Vec<(u8, Vec<u8>)>>>;

/// A running scan; dropping it stops it.
pub struct Scanner {
    watcher: BluetoothLEAdvertisementWatcher,
    token: i64,
}

impl Scanner {
    /// Starts an active scan; `on_advertisement` runs on Windows' threads.
    pub fn start(
        on_advertisement: impl Fn(Advertisement) + Send + Sync + 'static,
    ) -> Result<Scanner> {
        let cb: Callback = Arc::new(on_advertisement);
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
        // The last advertisement of each address, for its scan response.
        let last: Arc<Last> = Arc::default();
        let token = watcher.Received(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let a = args.ok()?;
                if let Ok(adv) = convert(a, &last) {
                    cb(adv);
                }
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Scanner { watcher, token })
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        let _ = self.watcher.Stop();
        let _ = self.watcher.RemoveReceived(self.token);
    }
}

fn convert(a: &BluetoothLEAdvertisementReceivedEventArgs, last: &Last) -> Result<Advertisement> {
    let address = a.BluetoothAddress()?;
    let adv = a.Advertisement()?;
    let list = adv.DataSections()?;
    let mut sections = Vec::new();
    for i in 0..list.Size()? {
        let s = list.GetAt(i)?;
        sections.push((s.DataType()?, bytes_of(&s.Data()?)?));
    }
    let kind = a.AdvertisementType()?;
    let mut map = last.lock().unwrap_or_else(|e| e.into_inner());
    if kind == BluetoothLEAdvertisementType::ScanResponse {
        if let Some(prev) = map.get(&address) {
            let mut all = prev.clone();
            all.extend(sections);
            sections = all;
        }
    } else {
        if map.len() > 4096 {
            map.clear();
        }
        map.insert(address, sections.clone());
    }
    drop(map);
    Ok(Advertisement {
        address,
        random: a.BluetoothAddressType()? == BluetoothAddressType::Random,
        rssi: a.RawSignalStrengthInDBm()?,
        tx_power: a
            .TransmitPowerLevelInDBm()
            .ok()
            .and_then(|r| r.Value().ok()),
        connectable: a.IsConnectable().unwrap_or(matches!(
            kind,
            BluetoothLEAdvertisementType::ConnectableUndirected
                | BluetoothLEAdvertisementType::ConnectableDirected
        )),
        record: record_of(&sections),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ad_structures() {
        let r = record_of(&[
            (0x01, vec![0x06]),
            (0x09, b"Mx".to_vec()),
            (0xff, vec![0x4c, 0, 1]),
        ]);
        assert_eq!(r, vec![2, 1, 6, 3, 9, b'M', b'x', 4, 0xff, 0x4c, 0, 1]);
    }
}
