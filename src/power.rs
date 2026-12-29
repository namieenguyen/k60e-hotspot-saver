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

    fn session(&self, enabled: bool) -> Session {
        Session {
            enabled,
            module_enabled: self.enabled(),
            running: self.monitor_running(),
            hotspot: self.hotspot_state(),
        }
    }

    pub fn webui_status(&self, mut out: impl Write) -> io::Result<()> {
        let session = self.session(self.saver_enabled()?);
        let dns_enabled = self.module.join(".dns-enabled").try_exists()?;
        write!(
            out,
            "{{\"enabled\":{},\"module_enabled\":{},\"running\":{},\
             \"hotspot\":\"{}\",\"policies\":[",
            session.enabled,
            session.module_enabled,
            session.running,
            session.hotspot_label()
        )?;
        for (index, policy) in self.policies().enumerate() {
            if index != 0 {
                write!(out, ",")?;
            }
            let (max, state) = policy.observation();
            let number = |khz: Option<u32>| khz.map_or_else(|| "null".into(), |n| n.to_string());
            write!(
                out,
                "{{\"name\":\"{}\",\"target_khz\":{},\"max_khz\":{},\"capped\":{},\
                 \"state\":\"{}\",\"saved_max_khz\":{},\"restore_pending\":{}}}",
                policy.name,
                policy.target,
                number(max),
                matches!(state, PolicyState::Capped(_)),
                state.key(),
                number(state.saved_max()),
                session.restore_pending(state)
            )?;
        }
        writeln!(
            out,
            "],\"dns_enabled\":{dns_enabled},\"applied_offset_mv\":0}}"
        )
    }

    pub fn status(&self, mut out: impl Write) -> io::Result<()> {
        let session = self.session(self.saver_enabled().unwrap_or(false));
        writeln!(out, "Hotspot interface ap0 is {}", session.hotspot_label())?;
        let mut pending = false;
        for policy in self.policies() {
            let (max, state) = policy.observation();
            let max = max.map_or_else(|| "unavailable".into(), |n| format!("{n} kHz"));
            let label = state.key().replace('_', " ");
            write!(
                out,
                "{} max {max} (target {}, {label}",
                policy.name, policy.target
            )?;
            if let Some(saved) = state.saved_max() {
                write!(out, ", saved {saved}")?;
            } else if matches!(state, PolicyState::Unowned) {
                write!(out, ", no saved limit")?;
            }
            if session.restore_pending(state) {
                pending = true;
                write!(out, ", restore pending")?;
            }
            writeln!(out, ")")?;
        }
        if pending && !session.module_enabled {
            writeln!(out, "Module disabled. Automatic retries unavailable.")?;
        } else if pending && !session.running {
            writeln!(out, "Monitor offline. Automatic retries unavailable.")?;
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

struct Session {
    enabled: bool,
    module_enabled: bool,
    running: bool,
    hotspot: Option<bool>,
}

impl Session {
    fn hotspot_label(&self) -> &'static str {
        match self.hotspot {
            Some(true) => "up",
            Some(false) => "down",
            None => "unavailable",
        }
    }

    fn restore_pending(&self, state: PolicyState) -> bool {
        // Monitor presence determines whether retries can run, not whether
        // a saved limit still needs restoration.
        !(self.module_enabled && self.enabled && self.hotspot == Some(true))
            && matches!(
                state,
                PolicyState::Capped(_) | PolicyState::StricterLimit(_)
            )
    }
}

#[derive(Clone, Copy)]
enum PolicyState {
    Capped(u32),
    StricterLimit(u32),
    Superseded(u32),
    Unowned,
    Unavailable,
}

impl PolicyState {
    fn key(self) -> &'static str {
        match self {
            Self::Capped(_) => "capped",
            Self::StricterLimit(_) => "stricter_limit",
            Self::Superseded(_) => "superseded",
            Self::Unowned => "unowned",
            Self::Unavailable => "unavailable",
        }
    }

    fn saved_max(self) -> Option<u32> {
        match self {
            Self::Capped(saved) | Self::StricterLimit(saved) | Self::Superseded(saved) => {
                Some(saved)
            }
            Self::Unowned | Self::Unavailable => None,
        }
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

    fn current_max(&self) -> io::Result<u32> {
        if fs::read_to_string(self.dir.join("scaling_driver"))?.trim() != "mtk-cpufreq-hw" {
            return Err(io::Error::other("unsupported driver"));
        }
        self.frequency("scaling_max_freq")
    }

    fn limits(&self) -> io::Result<(u32, u32)> {
        Ok((self.current_max()?, self.frequency("cpuinfo_max_freq")?))
    }

    // Keep the original module's record format. Only an unrestricted policy
    // could have been capped, so never trust an arbitrary saved frequency.
    fn snapshot(&self, hardware: u32) -> String {
        format!("{} {hardware} {}\n", self.boot, self.target)
    }

    fn classify(&self, max: u32, hardware: u32) -> io::Result<PolicyState> {
        if hardware <= self.target || fs::read(&self.record)? != self.snapshot(hardware).as_bytes()
        {
            return Ok(PolicyState::Unowned);
        }
        Ok(match max.cmp(&self.target) {
            std::cmp::Ordering::Equal => PolicyState::Capped(hardware),
            std::cmp::Ordering::Less => PolicyState::StricterLimit(hardware),
            std::cmp::Ordering::Greater => PolicyState::Superseded(hardware),
        })
    }

    fn observation(&self) -> (Option<u32>, PolicyState) {
        let Ok(max) = self.current_max() else {
            return (None, PolicyState::Unavailable);
        };
        let Ok(hardware) = self.frequency("cpuinfo_max_freq") else {
            return (Some(max), PolicyState::Unavailable);
        };
        let state = match self.classify(max, hardware) {
            Ok(state) => state,
            Err(e) if e.kind() == io::ErrorKind::NotFound => PolicyState::Unowned,
            Err(_) => PolicyState::Unavailable,
        };
        (Some(max), state)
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
        match self.classify(max, hardware)? {
            PolicyState::Capped(saved) => self.write_max(saved)?,
            PolicyState::StricterLimit(_) | PolicyState::Unavailable => return Ok(()),
            PolicyState::Superseded(_) | PolicyState::Unowned => {}
        }
        fs::remove_file(&self.record)
    }
}
