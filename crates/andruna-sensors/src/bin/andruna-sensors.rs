//! Lists the PC's sensors as Android sees them and prints the events each
//! gives for a while (ADR 0167): `andruna-sensors [seconds]`.

use std::sync::Arc;
use std::time::Duration;

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2);
    let present = andruna_sensors::host::present();
    if present.is_empty() {
        println!("no sensors");
        return;
    }
    for p in &present {
        let i = &p.info;
        println!(
            "{} (type {}): min delay {} us, fifo {}, flags {:#x}",
            i.name, i.kind, i.min_delay_us, i.fifo_max, i.flags
        );
        let name = i.name.clone();
        let sink: andruna_sensors::host::Sink = Arc::new(move |e| {
            println!("  {name}: t={} ns {:?}", e.timestamp_ns, e.values);
        });
        let run = andruna_sensors::host::Running::start(p, 200_000, 0, sink);
        std::thread::sleep(Duration::from_secs(secs));
        drop(run);
    }
}
