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
    match env::args().nth(1).as_deref() {
        Some("status") => device.status(io::stdout().lock()),
        Some("monitor") => {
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
            monitor(&device, &stop, || thread::sleep(Duration::from_secs(15)))
        }
        _ => Err(io::Error::other("usage: hotspot-saver status|monitor")),
    }
}

fn monitor(device: &Device, stop: &AtomicBool, mut wait: impl FnMut()) -> io::Result<()> {
    fs::create_dir_all(device.state())?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(device.state().join("lock"))?;
    lock.try_lock()?;

    let mut active = false;
    while !stop.load(Ordering::Relaxed) && device.enabled() {
        let up = device.hotspot_up();
        if up && !active {
            device.cap();
        } else if !up {
            // Retry restoration if a stricter thermal limit masked our cap.
            device.restore();
        }
        active = up;
        wait();
    }
    device.restore();
    Ok(())
}

#[cfg(test)]
mod tests;
