# K60E Hotspot Saver

A SukiSU module for the Redmi K60E (`rembrandt`) that limits CPU boost while the Wi-Fi hotspot is on. It aims to reduce heat and battery drain during tethering. Heavy transfers, VPN processing and foreground apps may run slower.

Version 1.1.0 moves the monitor and status report into a standalone ARM64 Rust executable. SukiSU still calls small shell scripts for installation, startup and Action. The module ID, frequency limits and saved state format are unchanged. You can install the ZIP over v1.0.0 and reboot.

**This module uses stock frequency steps.** The inspected kernel exposes a table of frequencies and voltages, but I could not verify a supported CPU voltage offset control. The module leaves the voltage table, governor, minimum frequencies and thermal protections alone. It also leaves tethering offload, DNS, VPN, Wi-Fi bands and cellular settings alone.

## Install

1. Use a rooted ARM64 K60E with SukiSU and a working module manager. The installer checks the vendor device name, CPU architecture, MediaTek driver and CPU policy files, then runs a read-only executable check. The hotspot interface must be `ap0`.
2. Download the module ZIP from [GitHub Releases](https://github.com/namieenguyen/k60e-hotspot-saver/releases) or [build it locally](#build-and-test). Look for a filename like `k60e_hotspot_saver-1.1.0-f50f762.zip`. For an Actions artifact, extract the outer archive once to get the module ZIP and checksum.
3. Copy the module ZIP to the phone. For example, with USB debugging enabled, run `adb push dist/k60e_hotspot_saver-1.1.0-f50f762.zip /sdcard/Download/` using your actual filename.
4. In SukiSU Manager, open **Modules**, select **Install from storage**, choose the module ZIP and reboot. No system overlay is needed.
5. Turn on the Wi-Fi hotspot, wait about 15 seconds, then tap **Action** on the module. Check for `ap0 is up` and `capped` next to each eligible policy. Turn the hotspot off and check again after another polling interval.

The Action button only reads status. You can also run it from a computer with root access through ADB.

```sh
adb shell "su -c 'sh /data/adb/modules/k60e_hotspot_saver/action.sh'"
```

## What changes

These are the observed stock maxima and the selected ceilings on the reference K60E running Android 16 with kernel 5.10.226 and driver `mtk-cpufreq-hw`.

| CPU policy | Cores | Stock maximum | Hotspot maximum |
| --- | --- | ---: | ---: |
| policy0 | 0–3 | 2.0 GHz | 1.5 GHz |
| policy4 | 4–6 | 3.0 GHz | 1.8 GHz |
| policy7 | 7 | 3.1 GHz | 1.9 GHz |

The [boot script](module/boot-completed.sh) starts a single [Rust monitor](src/main.rs) after boot. Every 15 seconds while the device is awake, it reads the administrative UP bit of `ap0`. The interface exists even when the hotspot is off. Any use of that interface can activate the profile, even without a connected client.

- On activation, [power.rs](src/power.rs) writes only `scaling_max_freq` in CPUFreq. The driver still picks lower speeds as needed. A cluster is skipped if its maximum is already restricted, the requested step is absent, the minimum is too high or the driver is unsupported.
- The monitor saves the original limits under the module's private `.state` directory, tied to the current boot. It makes one attempt per hotspot session. Android or another tuner can override the limits.
- When the hotspot goes down, the monitor restores a saved maximum only if the current value still matches its cap. If a lower limit is visible, it waits for the cap to reappear. A higher value supersedes the saved limit. Avoid running other CPU tuners because identical limits cannot be distinguished.

For background, see the [KernelSU module guide](https://kernelsu.org/guide/module.html) and [Linux CPUFreq documentation](https://docs.kernel.org/admin-guide/pm/cpufreq.html).

## Measure the result

Compare two unplugged 30-minute sessions, first with the module disabled and then enabled, rebooting between runs. Start at a similar battery temperature. Keep the phone in the same place with the screen off, the same hotspot band, client, signal conditions and workload. Record battery percentage, battery temperature and client throughput at the beginning and end. The Action screen reports battery temperature in °C. For either run, Android also reports `level` and `temperature` in `adb shell dumpsys battery` (temperature in tenths of a degree Celsius).

The modem, Wi-Fi radio, charging and software forwarding can still generate heat. The reference phone had tethering offload disabled and DNS and VPN modules installed. This module preserves that configuration. No reduction in temperature or battery drain has been measured yet.

## Troubleshooting and removal

- If Action reports `down or unavailable` while tethering, check `adb shell ip link show ap0`. A different interface name requires adapting the detector.
- If Action shows `no saved limit`, check the current maximum against the table. A policy may have been skipped or a write denied. Turn the hotspot off and on to retry. Do not disable SELinux or thermal management.
- To stop, turn off the hotspot, wait one polling interval, then disable or remove the module in SukiSU and reboot. Reboot also clears temporary CPU limits if the monitor was interrupted or a thermal restriction delayed restoration.

## Build and test

Install Git, Rust 1.89+ through rustup, Python 3.9+ and a POSIX shell. From a Git checkout, install the ARM64 target once and run the tests and builder.

```sh
rustup target add aarch64-unknown-linux-musl
cargo test --locked
python3 -m unittest discover -s tests
sh tests/power.sh
python3 tools/build.py
(cd dist && sha256sum -c *.sha256)
```

The Python packager invokes Cargo with the locked dependencies. The Rust toolchain's bundled linker builds a static ARM64 Linux executable for use under SukiSU. No Android NDK or Rust installation on the phone is required. On Windows, use Git Bash for shell commands and `python tools/build.py` if Python is installed as `python`. The ZIP and SHA-256 file are in `dist/`.

The last seven characters before `.zip` are the first seven digits of the Git commit hash. Local builds use the current `HEAD`, even with uncommitted changes. Use the accompanying `.zip.sha256` file to verify the archive contents.

## Automatic releases

[GitHub Actions](.github/workflows/module.yml) runs the tests, checks the ARM64 executable and uploads the verified ZIP and checksum. To publish a new version, increase `version` and `versionCode` in [module.prop](module/module.prop), match the version in [Cargo.toml](Cargo.toml), refresh `Cargo.lock` with `cargo check`, and merge or push to `main`.

After the checks pass, the workflow compares the version with the one before the push. A version increase creates the matching tag (for example, `v1.1.1`) at the tested commit and publishes a GitHub Release with generated notes, the ZIP and its checksum. You can also push a matching version tag to release an existing commit. Existing releases are skipped. Ordinary pushes with the same version, pull requests and manual runs only build and test.
