use super::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use tempfile::TempDir;

const FLAGS: &str = "sys/class/net/ap0/flags";
const BOOT: &str = "proc/sys/kernel/random/boot_id";
const CPU: &str = "sys/devices/system/cpu/cpufreq";
const STOCK: [u32; 3] = [2_000_000, 3_000_000, 3_100_000];
const CAPPED: [u32; 3] = [1_500_000, 1_800_000, 1_900_000];

#[test]
fn package_version_matches_module() {
    let version = concat!("version=v", env!("CARGO_PKG_VERSION"));
    assert!(
        include_str!("../module/module.prop")
            .lines()
            .any(|line| line == version)
    );
}

struct Fixture(TempDir);

impl Fixture {
    fn new() -> Self {
        let f = Self(tempfile::tempdir().unwrap());
        f.put("module.prop", "id=k60e_hotspot_saver");
        f.put(BOOT, "test-boot\n");
        for (n, max) in [0, 4, 7].into_iter().zip(STOCK) {
            f.cpu(n, "scaling_driver", "mtk-cpufreq-hw");
            f.cpu(n, "scaling_max_freq", max);
            f.cpu(n, "cpuinfo_max_freq", max);
            f.cpu(n, "scaling_min_freq", 500000);
            f.cpu(
                n,
                "scaling_available_frequencies",
                "1900000 1800000 1500000 500000 ",
            );
        }
        f
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn put(&self, path: &str, value: impl ToString) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value.to_string()).unwrap();
    }

    fn cpu(&self, n: u8, file: &str, value: impl ToString) {
        self.put(&format!("{CPU}/policy{n}/{file}"), value);
    }

    fn expect(&self, expected: [u32; 3]) {
        for (n, max) in [0, 4, 7].into_iter().zip(expected) {
            let path = self.path(&format!("{CPU}/policy{n}/scaling_max_freq"));
            assert_eq!(
                fs::read_to_string(path).unwrap().trim(),
                max.to_string(),
                "policy{n}"
            );
        }
    }

    fn device(&self) -> Device {
        Device::new(self.0.path(), self.0.path()).unwrap()
    }

    fn report(&self) -> Value {
        let mut out = Vec::new();
        self.device().webui_status(&mut out).unwrap();
        serde_json::from_slice(&out).unwrap()
    }

    fn action(&self) -> String {
        let mut out = Vec::new();
        self.device().status(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn cap(&self) {
        let device = self.device();
        fs::create_dir_all(device.state()).unwrap();
        device.cap();
    }
}

#[test]
fn flags_require_a_valid_up_bit() {
    let f = Fixture::new();
    let d = f.device();
    assert!(!d.hotspot_up());
    for flags in ["0x0", "0x1002", "0x", "0x+1", "0xz1", "1", "0xfffffffff"] {
        f.put(FLAGS, flags);
        assert!(!d.hotspot_up(), "{flags}");
    }
    for flags in ["0x1", "0x1003\n", "0xF"] {
        f.put(FLAGS, flags);
        assert!(d.hotspot_up(), "{flags}");
    }
}

#[test]
fn transitions_reapply_stock_resets_and_respect_other_limits() {
    let f = Fixture::new();
    let mut poll = 0;
    monitor(&f.device(), &AtomicBool::new(false), |delay| {
        poll += 1;
        let seconds = if (2..=4).contains(&poll) { 1 } else { 15 };
        assert_eq!(delay, Duration::from_secs(seconds));
        match poll {
            1 => {
                f.expect(STOCK);
                f.put(FLAGS, "0x1003");
            }
            2 => {
                f.expect(CAPPED);
                f.cpu(0, "scaling_max_freq", 1300000);
                f.cpu(4, "scaling_max_freq", 2200000);
                f.cpu(7, "scaling_max_freq", STOCK[2]);
            }
            3 => {
                f.expect([1300000, 2200000, CAPPED[2]]);
                f.cpu(7, "scaling_max_freq", STOCK[2]);
            }
            4 => {
                f.expect([1300000, 2200000, CAPPED[2]]);
                fs::remove_file(f.path(FLAGS)).unwrap();
            }
            5 => {
                f.expect([1300000, 2200000, STOCK[2]]);
                f.cpu(0, "scaling_max_freq", CAPPED[0]);
            }
            6 => {
                f.expect([STOCK[0], 2200000, STOCK[2]]);
                f.put("disable", "");
            }
            _ => panic!("monitor failed to stop"),
        }
    })
    .unwrap();
    assert_eq!(poll, 6);
}

#[test]
fn skips_ineligible_policies_independently() {
    let f = Fixture::new();
    f.cpu(0, "scaling_max_freq", 1700000);
    f.cpu(4, "scaling_min_freq", 2000000);
    f.cpu(
        7,
        "scaling_available_frequencies",
        "3100000 11900000 500000",
    );
    f.cap();
    f.expect([1700000, STOCK[1], STOCK[2]]);
    f.device().restore();
    f.expect([1700000, STOCK[1], STOCK[2]]);

    f.cpu(0, "scaling_max_freq", STOCK[0]);
    f.cpu(0, "scaling_driver", "unsupported");
    f.cpu(4, "scaling_min_freq", "unknown");
    f.cpu(7, "scaling_available_frequencies", "1900000");
    f.cap();
    f.expect([STOCK[0], STOCK[1], CAPPED[2]]);
}

#[test]
fn restores_only_same_boot_matching_records() {
    let f = Fixture::new();
    f.cap();
    f.expect(CAPPED);
    assert_eq!(
        fs::read_to_string(f.path(".state/policy0")).unwrap(),
        "test-boot 2000000 1500000\n"
    );
    f.put(".state/policy4", "test-boot 9999999 1800000\n");
    f.put(".state/policy7", "old-boot 3100000 1900000\n");
    f.device().restore();
    f.expect([STOCK[0], CAPPED[1], CAPPED[2]]);
    assert!(!f.path(".state/policy7").exists());
    f.put(BOOT, "");
    assert!(Device::new(f.0.path(), f.0.path()).is_err());
}

#[test]
fn failed_snapshot_prevents_write() {
    let f = Fixture::new();
    f.put(".state", "not a directory");
    f.device().cap();
    f.expect(STOCK);
}

#[test]
fn lock_is_exclusive_and_shutdown_restores() {
    for marker in ["disable", "remove", "signal"] {
        let f = Fixture::new();
        f.put(FLAGS, "0x1");
        let stop = AtomicBool::new(false);
        let d = f.device();
        monitor(&d, &stop, |_| {
            f.expect(CAPPED);
            assert!(monitor(&d, &stop, |_| panic!("duplicate monitor")).is_err());
            if marker == "signal" {
                stop.store(true, Ordering::Relaxed);
            } else {
                f.put(marker, "");
            }
        })
        .unwrap();
        f.expect(STOCK);
    }
}

#[test]
fn status_is_read_only() {
    let f = Fixture::new();
    f.put(FLAGS, "0x1");
    f.put("sys/class/power_supply/battery/temp", 237);
    f.put("sys/class/power_supply/battery/capacity", 43);
    let mut out = Vec::new();
    f.device().status(&mut out).unwrap();
    f.expect(STOCK);
    assert!(!f.path(".state").exists());
    let output = String::from_utf8(out).unwrap();
    for text in ["ap0 is up", "no saved limit", "23.7 C", "43%"] {
        assert!(output.contains(text), "{output}");
    }
    f.cap();
    let mut out = Vec::new();
    f.device().status(&mut out).unwrap();
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("capped, saved 3000000")
    );
    f.expect(CAPPED);
}

#[test]
fn saver_toggle_restores_and_resumes_while_hotspot_stays_up() {
    let f = Fixture::new();
    f.put(FLAGS, "0x1");
    let d = f.device();
    let stop = AtomicBool::new(false);
    let mut poll = 0;
    monitor(&d, &stop, |_| {
        poll += 1;
        match poll {
            1 => {
                f.expect(CAPPED);
                d.set_saver(false).unwrap();
                d.set_saver(false).unwrap();
                f.expect(CAPPED);
                f.cpu(0, "scaling_max_freq", 1300000);
            }
            2 => {
                f.expect([1300000, STOCK[1], STOCK[2]]);
                assert!(!f.device().saver_enabled().unwrap());
                assert!(!f.path("disable").exists());
                f.cpu(0, "scaling_max_freq", CAPPED[0]);
            }
            3 => {
                f.expect(STOCK);
                d.set_saver(true).unwrap();
                d.set_saver(true).unwrap();
                f.expect(STOCK);
            }
            4 => {
                f.expect(CAPPED);
                stop.store(true, Ordering::Relaxed);
            }
            _ => panic!("monitor failed to stop"),
        }
    })
    .unwrap();
    f.expect(STOCK);
    assert!(!f.path(".state/monitor").exists());
}

#[test]
fn saver_setting_survives_boot_and_respects_manager_disable() {
    let f = Fixture::new();
    f.device().set_saver(false).unwrap();
    f.put(BOOT, "new-boot\n");
    f.put(FLAGS, "0x1");
    f.device().set_saver(false).unwrap();
    let stop = AtomicBool::new(false);
    monitor(&f.device(), &stop, |_| {
        f.expect(STOCK);
        assert!(!f.device().saver_enabled().unwrap());
        stop.store(true, Ordering::Relaxed);
    })
    .unwrap();
    f.put("disable", "");
    assert!(f.device().set_saver(true).is_err());
    assert!(!f.device().saver_enabled().unwrap());
    assert!(f.path("disable").exists());
}

#[test]
fn dns_is_opt_in_and_independent_of_cpu_saving() {
    let f = Fixture::new();
    let d = f.device();
    let check = |enabled| {
        assert_eq!(f.report()["dns_enabled"], enabled);
        assert_eq!(f.path(".dns-enabled").is_file(), enabled);
    };
    check(false);
    d.set_saver(false).unwrap();
    d.set_dns(true).unwrap();
    d.set_dns(true).unwrap();
    assert!(!d.saver_enabled().unwrap());
    f.put(BOOT, "next-boot");
    check(true);
    d.set_saver(true).unwrap();
    check(true);
    d.set_dns(false).unwrap();
    d.set_dns(false).unwrap();
    check(false);
    assert!(d.saver_enabled().unwrap());
    f.put("disable", "");
    assert!(d.set_dns(true).is_err());
    check(false);
    f.expect(STOCK);
}

#[test]
fn webui_status_reports_current_ownership_and_process_without_writes() {
    let f = Fixture::new();
    let d = f.device();
    let status = f.report();
    assert_eq!(status["running"], false);
    assert_eq!(status["hotspot"], "unavailable");
    assert_eq!(status["applied_offset_mv"], 0);
    assert!(!f.path(".state").exists());
    assert!(!f.path(".paused").exists());
    f.expect(STOCK);

    f.put(FLAGS, "0x1");
    f.cpu(4, "scaling_max_freq", CAPPED[1]);
    f.cpu(7, "scaling_driver", "unsupported");
    f.cap();
    let pid = std::process::id();
    d.record_monitor().unwrap();
    let cmdline = format!("{}\0monitor\0", f.path("hotspot-saver").display());
    f.put(&format!("proc/{pid}/cmdline"), &cmdline);
    let status = f.report();
    assert_eq!(status["running"], true);
    assert_eq!(status["hotspot"], "up");
    assert_eq!(
        status["policies"],
        json!([
            {"name":"policy0","target_khz":1500000,"max_khz":1500000,"capped":true,
             "state":"capped","saved_max_khz":2000000,"restore_pending":false},
            {"name":"policy4","target_khz":1800000,"max_khz":1800000,"capped":false,
             "state":"unowned","saved_max_khz":null,"restore_pending":false},
            {"name":"policy7","target_khz":1900000,"max_khz":null,"capped":false,
             "state":"unavailable","saved_max_khz":null,"restore_pending":false}
        ])
    );
    f.put(&format!("proc/{pid}/cmdline"), "unrelated\0monitor\0");
    assert_eq!(f.report()["running"], false);
    f.put(&format!("proc/{pid}/cmdline"), cmdline);
    f.put(FLAGS, "0x0");
    f.put(BOOT, "new-boot\n");
    let status = f.report();
    assert_eq!(status["running"], false);
    assert_eq!(status["hotspot"], "down");
    assert_eq!(status["policies"][0]["state"], "unowned");
    for policy in status["policies"].as_array().unwrap() {
        assert_eq!(policy["capped"], false);
        assert_eq!(policy["restore_pending"], false);
        assert!(policy["saved_max_khz"].is_null());
    }
    assert!(f.path(".state/policy0").exists());
    f.expect([CAPPED[0], CAPPED[1], STOCK[2]]);
}

#[test]
fn reports_follow_mixed_limits_through_pause_and_recovery() {
    let f = Fixture::new();
    f.put(FLAGS, "0x1");
    f.cap();
    f.cpu(0, "scaling_max_freq", 1300000);
    f.cpu(4, "scaling_max_freq", 2200000);
    let active = f.report();
    let policies = &active["policies"];
    assert_eq!(policies[0]["state"], "stricter_limit");
    assert_eq!(policies[0]["saved_max_khz"], STOCK[0]);
    assert_eq!(policies[1]["state"], "superseded");
    assert_eq!(policies[1]["saved_max_khz"], STOCK[1]);
    for policy in policies.as_array().unwrap() {
        assert_eq!(policy["restore_pending"], false);
    }
    let d = f.device();
    d.set_saver(false).unwrap();
    let action = f.action();
    assert!(action.contains(
        "policy0 max 1300000 kHz (target 1500000, stricter limit, saved 2000000, restore pending)"
    ));
    assert!(action.contains("policy4 max 2200000 kHz (target 1800000, superseded, saved 3000000)"));
    assert!(action.contains("capped, saved 3100000, restore pending"));
    assert!(action.contains("offline"));
    let paused = f.report();
    let policies = &paused["policies"];
    assert_eq!(policies[0]["restore_pending"], true);
    assert_eq!(policies[0]["capped"], false);
    assert_eq!(policies[1]["restore_pending"], false);
    assert_eq!(policies[2]["restore_pending"], true);
    assert!(f.path(".state/policy4").exists());
    f.expect([1300000, 2200000, CAPPED[2]]);

    d.restore();
    f.expect([1300000, 2200000, STOCK[2]]);
    let after = f.report();
    assert_eq!(after["policies"][0]["restore_pending"], true);
    assert_eq!(after["policies"][1]["state"], "unowned");
    assert_eq!(after["policies"][2]["restore_pending"], false);
    f.cpu(0, "scaling_max_freq", CAPPED[0]);
    d.restore();
    f.expect([STOCK[0], 2200000, STOCK[2]]);
    assert_eq!(f.report()["policies"][0]["restore_pending"], false);
    assert!(!f.action().contains("restore pending"));
}

#[test]
fn reports_distinguish_invalid_and_unreadable_records_without_removing_them() {
    let f = Fixture::new();
    f.cap();
    f.put(".state/policy0", "bad record");
    fs::remove_file(f.path(".state/policy4")).unwrap();
    fs::create_dir(f.path(".state/policy4")).unwrap();
    f.cpu(7, "cpuinfo_max_freq", "unreadable");
    let status = f.report();
    for (i, state) in ["unowned", "unavailable", "unavailable"]
        .into_iter()
        .enumerate()
    {
        let policy = &status["policies"][i];
        assert_eq!(policy["state"], state);
        assert_eq!(policy["max_khz"], CAPPED[i]);
        assert_eq!(policy["capped"], false);
        assert_eq!(policy["restore_pending"], false);
        assert!(policy["saved_max_khz"].is_null());
    }
    let action = f.action();
    assert!(action.contains("unowned, no saved limit"));
    assert!(action.contains("policy4 max 1800000 kHz (target 1800000, unavailable"));
    assert!(f.path(".state/policy0").is_file());
    f.device().restore();
    f.expect(CAPPED);
    assert!(!f.path(".state/policy0").exists());
    assert!(f.path(".state/policy4").is_dir());
    assert!(f.path(".state/policy7").is_file());
}

#[test]
fn restoration_is_pending_on_hotspot_loss_or_module_disable() {
    let f = Fixture::new();
    f.cap();
    for flags in ["0x0", "invalid"] {
        f.put(FLAGS, flags);
        assert_eq!(f.report()["policies"][0]["restore_pending"], true);
        assert!(f.action().contains("restore pending"));
    }
    f.put(FLAGS, "0x1");
    f.put("disable", "");
    assert_eq!(f.report()["policies"][0]["restore_pending"], true);
    assert!(f.action().contains("restore pending"));
    f.expect(CAPPED);
}
