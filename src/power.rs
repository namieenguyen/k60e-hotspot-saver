use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const POLICIES: [(&str, u32); 3] = [
    ("policy0", 1_500_000),
    ("policy4", 1_800_000),
    ("policy7", 1_900_000),
];

pub struct Device {
    module: PathBuf,
    root: PathBuf,
    boot: String,
}

impl Device {
    pub fn new(module: &Path, root: &Path) -> io::Result<Self> {
        let boot = fs::read_to_string(root.join("proc/sys/kernel/random/boot_id"))?;
        let boot = boot.trim();
        if boot.is_empty() || boot.contains(char::is_whitespace) {
            return Err(io::Error::other("invalid boot ID"));
        }
        Ok(Self {
            module: module.into(),
            root: root.into(),
            boot: boot.into(),
        })
    }

    pub fn enabled(&self) -> bool {
        self.module.join("module.prop").is_file()
            && !self.module.join("disable").exists()
            && !self.module.join("remove").exists()
    }

    pub fn state(&self) -> PathBuf {
        self.module.join(".state")
    }

    pub fn saver_enabled(&self) -> io::Result<bool> {
        Ok(!self.module.join(".paused").try_exists()?)
    }

    pub fn set_saver(&self, enabled: bool) -> io::Result<()> {
        self.set_marker(".paused", !enabled)
    }

    pub fn set_dns(&self, enabled: bool) -> io::Result<()> {
        self.set_marker(".dns-enabled", enabled)
    }

    fn set_marker(&self, name: &str, present: bool) -> io::Result<()> {
        if !self.enabled() {
            return Err(io::Error::other("SukiSU module is disabled or unavailable"));
        }
        let marker = self.module.join(name);
        if !present {
            match fs::remove_file(marker) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        } else {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(marker)?;
            Ok(())
        }
    }

    pub fn record_monitor(&self) -> io::Result<PathBuf> {
        let path = self.state().join("monitor");
        fs::write(&path, format!("{} {}\n", self.boot, std::process::id()))?;
        Ok(path)
    }

    fn monitor_running(&self) -> bool {
        fn process_id(record: &str, boot: &str) -> Option<u32> {
            let (record_boot, pid) = record.trim_end().split_once(' ')?;
            (record_boot == boot).then_some(())?;
            pid.parse().ok().filter(|&pid| pid != 0)
        }

        // Check the same-boot process and its command line without taking the monitor lock.
        let Some(pid) = fs::read_to_string(self.state().join("monitor"))
            .ok()
            .and_then(|record| process_id(&record, &self.boot))
        else {
            return false;
        };
        let process = self.root.join(format!("proc/{pid}"));
        let Ok(cmdline) = fs::read(process.join("cmdline")) else {
            return false;
        };
        let bin = self.module.join("hotspot-saver");
        let mut args = cmdline.split(|&b| b == 0);
        let program = args.next();
        args.next() == Some(b"monitor")
            && (program == Some(bin.as_os_str().as_encoded_bytes())
                || fs::read_link(process.join("exe")).is_ok_and(|exe| exe == bin))
    }

    pub fn hotspot_up(&self) -> bool {
        self.hotspot_state() == Some(true)
    }

    fn hotspot_state(&self) -> Option<bool> {
        // ap0 persists when down and operstate can be unknown. Test IFF_UP.
        let text = fs::read_to_string(self.root.join("sys/class/net/ap0/flags")).ok()?;
        text.trim()
            .strip_prefix("0x")
            .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(|flags| flags & 1 != 0)
    }

    fn policies(&self) -> impl Iterator<Item = Policy<'_>> {
        POLICIES.into_iter().map(|(name, target)| Policy {
            name,
            target,
            dir: self.root.join("sys/devices/system/cpu/cpufreq").join(name),
            record: self.state().join(name),
            boot: &self.boot,
        })
    }

    pub fn cap(&self) {
        for policy in self.policies() {
            if let Err(err) = policy.cap() {
                eprintln!("{} cap failed: {err}", policy.name);
            }
        }
    }

    pub fn restore(&self) {
        for policy in self.policies() {
            if let Err(err) = policy.restore() {
                eprintln!("{} restore failed: {err}", policy.name);
            }
        }
    }

    pub fn webui_status(&self, mut out: impl Write) -> io::Result<()> {
        let hotspot = match self.hotspot_state() {
            Some(true) => "up",
            Some(false) => "down",
            None => "unavailable",
        };
        let enabled = self.saver_enabled()?;
        let dns_enabled = self.module.join(".dns-enabled").try_exists()?;
        let module_enabled = self.enabled();
        let running = self.monitor_running();
        write!(
            out,
            "{{\"enabled\":{enabled},\"module_enabled\":{module_enabled},\"running\":{running},\
             \"hotspot\":\"{hotspot}\",\"policies\":["
        )?;
        for (index, policy) in self.policies().enumerate() {
            if index != 0 {
                write!(out, ",")?;
            }
            let name = policy.name;
            let target = policy.target;
            write!(out, "{{\"name\":\"{name}\",\"target_khz\":{target},")?;
            if let Ok((max, hardware)) = policy.limits() {
                let capped = max == target && policy.owned(hardware).unwrap_or(false);
                write!(out, "\"max_khz\":{max},\"capped\":{capped}}}")?;
            } else {
                write!(out, "\"max_khz\":null,\"capped\":false}}")?;
            }
        }
        writeln!(
            out,
            "],\"dns_enabled\":{dns_enabled},\"applied_offset_mv\":0}}"
        )
    }

    pub fn status(&self, mut out: impl Write) -> io::Result<()> {
        let ap = if self.hotspot_up() {
            "up"
        } else {
            "down or unavailable"
        };
        writeln!(out, "Hotspot interface ap0 is {ap}")?;
        for policy in self.policies() {
            let name = policy.name;
            let target = policy.target;
            let Ok((max, hardware)) = policy.limits() else {
                writeln!(out, "{name} unavailable or unsupported")?;
                continue;
            };
            let status = if policy.owned(hardware).unwrap_or(false) {
                let capped = if max == target { "capped, " } else { "" };
                format!("{capped}saved {hardware}")
            } else {
                "no saved limit".into()
            };
            writeln!(out, "{name} max {max} kHz (target {target}, {status})")?;
        }
        let battery = self.root.join("sys/class/power_supply/battery");
        if let Ok(temp) = fs::read_to_string(battery.join("temp"))
            && let Ok(tenths) = temp.trim().parse::<i32>()
        {
            writeln!(out, "Battery temperature {:.1} C", f64::from(tenths) / 10.0)?;
        }
        if let Ok(capacity) = fs::read_to_string(battery.join("capacity"))
            && let Ok(level) = capacity.trim().parse::<u8>()
        {
            writeln!(out, "Battery level {level}%")?;
        }
        Ok(())
    }
}

struct Policy<'a> {
    name: &'static str,
    target: u32,
    dir: PathBuf,
    record: PathBuf,
    boot: &'a str,
}

impl Policy<'_> {
    fn frequency(&self, file: &str) -> io::Result<u32> {
        let value = fs::read_to_string(self.dir.join(file))?;
        value
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&khz| khz > 0)
            .ok_or_else(|| io::Error::other(format!("invalid {file}")))
    }

    fn limits(&self) -> io::Result<(u32, u32)> {
        if fs::read_to_string(self.dir.join("scaling_driver"))?.trim() != "mtk-cpufreq-hw" {
            return Err(io::Error::other("unsupported driver"));
        }
        Ok((
            self.frequency("scaling_max_freq")?,
            self.frequency("cpuinfo_max_freq")?,
        ))
    }

    // Keep the original module's record format. Only an unrestricted policy
    // could have been capped, so never trust an arbitrary saved frequency.
    fn snapshot(&self, hardware: u32) -> String {
        format!("{} {hardware} {}\n", self.boot, self.target)
    }

    fn owned(&self, hardware: u32) -> io::Result<bool> {
        Ok(hardware > self.target
            && fs::read(self.record.as_path())? == self.snapshot(hardware).as_bytes())
    }

    fn write_max(&self, khz: u32) -> io::Result<()> {
        // sysfs expects a single write. Never create a missing control.
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(self.dir.join("scaling_max_freq"))?;
        file.write_all(format!("{khz}\n").as_bytes())
    }

    fn cap(&self) -> io::Result<()> {
        let (max, hardware) = self.limits()?;
        if max != hardware
            || self.target >= max
            || self.frequency("scaling_min_freq")? > self.target
        {
            return Ok(());
        }
        let steps = fs::read_to_string(self.dir.join("scaling_available_frequencies"))?;
        if !steps
            .split_ascii_whitespace()
            .any(|s| s.parse() == Ok(self.target))
        {
            return Ok(());
        }
        let tmp = self.record.with_extension("tmp");
        fs::write(&tmp, self.snapshot(hardware))?;
        fs::rename(tmp, &self.record)?;
        // A different power manager may have changed the limit during the save.
        match self.frequency("scaling_max_freq") {
            Ok(current) if current == max => {
                if let Err(err) = self.write_max(self.target) {
                    fs::remove_file(&self.record)?;
                    return Err(err);
                }
            }
            _ => fs::remove_file(&self.record)?,
        }
        Ok(())
    }

    fn restore(&self) -> io::Result<()> {
        if !self.record.try_exists()? {
            return Ok(());
        }
        let (max, hardware) = self.limits()?;
        if self.owned(hardware)? {
            if max < self.target {
                return Ok(());
            }
            if max == self.target {
                self.write_max(hardware)?;
            }
        }
        fs::remove_file(&self.record)
    }
}
