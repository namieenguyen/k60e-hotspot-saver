# K60E Hotspot Saver

K60E Hotspot Saver is a SukiSU module that caps CPU boost while the Wi-Fi hotspot is on. It aims to reduce heat and battery drain during tethering. CPU-heavy tasks such as VPN processing may run slower. Power and temperature savings have yet to be measured.

> **Compatibility:** This module was built for and tested only on the Redmi K60E (`rembrandt`) running LineageOS 23.2 GSI (ARM64 Android 16). The test device used kernel 5.10.226, the `mtk-cpufreq-hw` CPUFreq driver, and `ap0` for the hotspot. Other devices, ROMs, and kernels are untested.

## Install

1. Make sure the phone is rooted with SukiSU and has SukiSU Manager installed.
2. Download `k60e_hotspot_saver-<version>-<short SHA>.zip` from [GitHub Releases](https://github.com/namieenguyen/k60e-hotspot-saver/releases) or get it by [building locally](#build). If you downloaded a GitHub Actions artifact, extract the outer archive to find the module ZIP and its checksum.
3. Copy the module ZIP to the phone. In SukiSU Manager, open **Modules**, select **Install from storage**, choose the ZIP, and reboot. Use the same steps to install over an earlier version.
4. Open the module's **WebUI** from **Modules** in SukiSU Manager. Turn on the Wi-Fi hotspot and allow one polling interval (about 15 seconds) for the status to show **Hotspot caps active**. The page shows the current CPU limits and how many caps the saver owns.

The installer checks the vendor device name, ARM64 ABI, and CPUFreq driver and files for all three policies, then runs the executable in read-only status mode. [Installer](module/customize.sh)

## Update in SukiSU Manager

If you installed v1.2.0 or earlier, install v1.2.1 or later from storage and reboot to enable update checks. SukiSU Manager checks for newer releases when you open or refresh **Modules**. Tap **Update** on K60E Hotspot Saver when it appears, install the update, and reboot.

The release workflow publishes `update.json` with the packaged `versionCode` and direct links to the ZIP and changelog. Increase both the module version and `versionCode` for each new release.

## WebUI and status

Use **Enable hotspot saver** to pause or resume capping. The setting survives reboot. After you pause, the monitor restores its caps on the next poll when it can do so safely. Resuming while the hotspot is already on lets the monitor apply caps on the next poll. The **CPU undervolt** card reports **No offset applied** because the module only sets CPU frequency limits.

The WebUI uses locally bundled [Google Material Symbols](https://developers.google.com/fonts/docs/material_symbols) under the [Apache 2.0 license](module/webroot/material-symbols-LICENSE.txt).

Action is read-only. It shows the hotspot state, current and target limits, any saved maximum, and battery temperature and charge level when available. You can run the same check over ADB from a computer with USB debugging enabled and root access granted to the ADB shell.

```sh
adb shell "su -c 'sh /data/adb/modules/k60e_hotspot_saver/action.sh'"
```

To remove the module, turn off the hotspot and wait one polling interval. Then remove it in SukiSU Manager and reboot.

## How it works

SukiSU starts the Rust monitor after boot. A file lock allows one monitor per module directory. The monitor checks the low bit (`IFF_UP`) in `/sys/class/net/ap0/flags` while the phone is awake. It polls every 15 seconds while waiting for the hotspot or when the saver is paused, and every second while the hotspot and saver are both on. The interface stays present when the hotspot is off, and its operational state can be `unknown`. Any service that brings `ap0` up can trigger the caps, even with zero connected clients. [Boot launcher](module/boot-completed.sh) · [Monitor](src/main.rs)

The stock maxima are approximate readings from the test device. The table uses GHz for both columns. CPUFreq takes values in kHz, so the module writes a 1.5 GHz cap as `1500000`.

| CPU policy | Cores | Stock maximum | Hotspot cap |
| --- | --- | ---: | ---: |
| `policy0` | 0–3 | 2.0 GHz | 1.5 GHz |
| `policy4` | 4–6 | 3.0 GHz | 1.8 GHz |
| `policy7` | 7 | 3.1 GHz | 1.9 GHz |

1. **Apply the caps.** On each active poll, the monitor checks each policy independently. It requires `mtk-cpufreq-hw`, a current maximum equal to the hardware maximum, and a cap listed in `scaling_available_frequencies` that is below that maximum and at or above `scaling_min_freq`. A reset to the hardware maximum makes the policy eligible again on the next poll.
2. **Save before writing.** For each eligible policy, the monitor records the original maximum, the cap, and the current boot ID in the module's `.state` directory. It rechecks `scaling_max_freq` before writing the cap.
3. **Restore when the hotspot goes down or the saver is paused.** The monitor restores a valid saved maximum from the current boot if the current limit still matches its cap. If the current limit is lower, it leaves that limit in place and retries while the hotspot is down or the saver is paused. If the current limit is higher, it drops the saved record and keeps the newer limit. It also attempts restoration on exit when the module is disabled or marked for removal, or when it receives `SIGHUP`, `SIGINT`, or `SIGTERM`. [CPUFreq logic](src/power.rs)

The module uses stock CPU frequency steps and writes only `scaling_max_freq`. The CPU governor can still pick lower speeds, and Android thermal management can still impose stricter limits. CPU voltages and Android networking settings are outside the profile.

## Possible conflicts with other modules

- **CPU tuners, performance profiles, and battery savers** can write the same CPUFreq limits. Hotspot Saver leaves limits below the hardware maximum in place. A minimum above the target also prevents the cap. The MediaTek Power HAL can briefly reset the caps to the hardware maximum between polls.
- **Tuners that set the same cap** are harder to distinguish. If a second tuner sets the same value, Hotspot Saver can interpret it as its own cap and restore the saved maximum when the hotspot turns off. Use one module to manage CPU frequency limits during tethering.
- **Hotspot or Wi-Fi modules** can affect detection if they bring `ap0` up for another purpose or move tethering to a different interface. To check the interface when Action reports `down or unavailable`, run `adb shell ip link show ap0`.

## Build

Install Git and Rust 1.89 or newer through rustup. Run these commands from the root of a Git checkout in a POSIX shell. On Windows, use Git Bash or MSYS2.

```sh
rustup target add aarch64-unknown-linux-musl
cargo test --locked --workspace
sh tests/power.sh
cargo run --locked -p packager
(cd dist && sha256sum -c -- *.sha256)
```

The Rust packager uses the bundled `rust-lld` linker to build a static ARM64 executable without an Android NDK. It writes the installable ZIP and its `.zip.sha256` checksum to `dist/`. The ZIP filename uses the numeric module version and the first seven characters of the current Git commit hash, even when the working tree has local edits. [Packager](tools/packager/src/main.rs)
