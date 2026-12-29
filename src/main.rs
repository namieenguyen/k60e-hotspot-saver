mod power;

use power::Device;
use std::fs::{self, File};
use std::io;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{env, thread};

fn main() -> io::Result<()> {
    let mut module = env::current_exe()?;
    module.pop();
    let device = Device::new(&module, std::path::Path::new("/"))?;
    let mut args = env::args().skip(1);
    match (args.next().as_deref(), args.next().as_deref(), args.next()) {
        (Some("status"), None, None) => device.status(io::stdout().lock()),
        (Some("webui-status"), None, None) => device.webui_status(io::stdout().lock()),
        (Some("saver"), Some("on"), None) => device.set_saver(true),
        (Some("saver"), Some("off"), None) => device.set_saver(false),
        (Some("dns"), Some("on"), None) => device.set_dns(true),
        (Some("dns"), Some("off"), None) => device.set_dns(false),
        (Some("monitor"), None, None) => {
            let vendor = Command::new("/system/bin/getprop")
                .arg("ro.product.vendor.device")
                .output()?;
            if !vendor.status.success() || vendor.stdout.trim_ascii() != b"rembrandt" {
                return Err(io::Error::other("unsupported device"));
            }
            let stop = Arc::new(AtomicBool::new(false));
            #[cfg(unix)]
            {
                use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
                for signal in [SIGHUP, SIGINT, SIGTERM] {
                    signal_hook::flag::register(signal, stop.clone())?;
                }
            }
            monitor(&device, &stop, thread::sleep)
        }
        _ => Err(io::Error::other(
            "usage: hotspot-saver status|webui-status|saver on|saver off|dns on|dns off|monitor",
        )),
    }
}

fn monitor(device: &Device, stop: &AtomicBool, mut wait: impl FnMut(Duration)) -> io::Result<()> {
    fs::create_dir_all(device.state())?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(device.state().join("lock"))?;
    lock.try_lock()?;
    let presence = device.record_monitor()?;

    while !stop.load(Ordering::Relaxed) && device.enabled() {
        let up = device.saver_enabled().unwrap_or(false) && device.hotspot_up();
        let delay = if up {
            // The vendor power HAL can reset caps during a hotspot session.
            device.cap();
            Duration::from_secs(1)
        } else {
            // Retry restoration if a stricter thermal limit masked our cap.
            device.restore();
            Duration::from_secs(15)
        };
        wait(delay);
    }
    device.restore();
    match fs::remove_file(presence) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests;
