# K60E Hotspot Saver

K60E Hotspot Saver is a SukiSU module that caps CPU boost while the Wi-Fi hotspot is on. It aims to reduce heat and battery drain during tethering. CPU-heavy tasks such as VPN processing may run slower. Power and temperature savings have yet to be measured.

The optional [hotspot DNS fix](#hotspot-dns-fix) helps clients on GSIs where the phone advertises a DNS gateway that never answers. It is **off by default** because it sends those queries to Cloudflare in plaintext.

> **Compatibility:** This module was built for and tested only on the Redmi K60E (`rembrandt`) running LineageOS 23.2 GSI (ARM64 Android 16). The test device used kernel 5.10.226, the `mtk-cpufreq-hw` CPUFreq driver, and `ap0` for the hotspot. Other devices, ROMs, and kernels are untested.

## Install

1. Make sure the phone is rooted with SukiSU and has SukiSU Manager installed.
2. Download `k60e_hotspot_saver-<version>-<short SHA>.zip` from [GitHub Releases](https://github.com/namieenguyen/k60e-hotspot-saver/releases) or get it by [building locally](#build). If you downloaded a GitHub Actions artifact, extract the outer archive to find the module ZIP and its checksum.
3. Copy the module ZIP to the phone. In SukiSU Manager, open **Modules**, select **Install from storage**, choose the ZIP, and reboot. Use the same steps to install over an earlier version.
4. Open the module's **WebUI** from **Modules** in SukiSU Manager. Turn on the Wi-Fi hotspot and allow one polling interval (about 15 seconds) for the status to show **Hotspot caps active**. The page shows the current CPU limits and how many caps the saver owns.

The [installer](module/customize.sh) checks the vendor device name, ARM64 ABI, and CPUFreq driver and files for all three policies, then runs the executable in read-only status mode. The DNS fix also needs Android's `/system/bin/ip` and `/system/bin/iptables`. If either is missing, the installer warns you and CPU saving still works.

## Hotspot DNS fix

On the affected LineageOS 23.2 GSI with Xiaomi's Android 14 vendor base, hotspot clients can reach IPv4 addresses but fail to resolve names. The [standalone fix](https://github.com/namieenguyen/k60e-gsi-hotspot-fix) is now included. IPv4 forwarding must already work and the upstream network must allow access to `1.1.1.1` on port 53.

**Privacy.** Cloudflare receives unencrypted DNS queries sent by clients to the current `ap0` IPv4 gateway on UDP or TCP port 53. This includes lookups clients send to the gateway to find an encrypted DNS provider. The phone's Private DNS setting does not protect these queries. Carrier or local names may fail to resolve. The fix leaves the phone's own queries, other DNS destinations, IPv6, DNS over TLS and DNS over HTTPS alone.

1. If you use the standalone **K60E Hotspot DNS Fix**, remove it and reboot. The integrated service skips forwarding while the standalone module is enabled.
2. In the WebUI, turn on **Fix hotspot DNS**. This setting survives reboot and works even when CPU saving is paused. Allow up to 15 seconds for the service to notice the switch.
3. Turn on the hotspot and connect a client using DHCP. Disable the client's mobile data and open <https://example.com>. Reconnect the client if it cached a DNS failure.
4. Tap **Action** to check the current gateway, forwarding rules and connection counters. The counters track new connections. TCP can stay at zero for UDP-only clients. Restart the hotspot and repeat the checks.

Turn the switch off if your ROM gains a working DNS proxy or you want to stop forwarding. The WebUI confirms your saved preference. Tap **Action** to check cleanup separately, even if the switch already shows off.

| Action result | What it means |
| --- | --- |
| **Off** | The module's hotspot hook and private chain are both absent. |
| **Cleanup pending** | The hook is still attached. Client DNS queries may still be forwarded. |
| **Partially cleaned** | The hook is detached. The private chain remains, but new queries cannot reach it through that hook. |
| **Unknown** | Action could not verify the firewall state. Check again after a few seconds. |

Existing connections may retain earlier redirects until their mappings expire. The module leaves Android's connection tracking and other modules' rules alone. Action reports a standalone DNS conflict separately, so **Off** only describes this module's rules.

The [DNS service](module/service.sh) checks for a global IPv4 address on an up `ap0` every three seconds while enabled. It updates [its rules](module/hotspot.sh) on address changes and checks for missing rules every 30 seconds. It defers repair if inspection fails. Both rules go into `K60E_SAVER_DNS` before the service attaches its `ap0` hook to `PREROUTING`.

Cleanup starts when the hotspot or gateway disappears, the fix or module is disabled, or the standalone module is enabled. It detaches all matching hooks before removing the private chain. Cleanup only needs `iptables` and can proceed without `ip`. The running loop waits three seconds between failed attempts and returns to 15-second polling after verified opt-out cleanup. On shutdown and uninstall, each script makes up to three attempts with a one-second pause between them.

## Update in SukiSU Manager

If you installed v1.2.0 or earlier, install v1.2.1 or later from storage and reboot to enable update checks. SukiSU Manager checks for newer releases when you open or refresh **Modules**. Tap **Update** on K60E Hotspot Saver when it appears, install the update, and reboot.

The release workflow publishes `update.json` with the packaged `versionCode` and direct links to the ZIP and changelog. Increase both the module version and `versionCode` for each new release.

## WebUI and status

You can tap either switch during a status refresh. Both switches lock while the WebUI checks your change and keep their last confirmed positions. If the module is disabled or the refresh fails before the change starts, the WebUI cancels the request. After a command timeout, it checks the saved setting without repeating the command. If it cannot read the result, the switches stay locked until a successful refresh. The WebUI checks every four seconds while visible.

The switches show saved preferences. CPU limits and DNS forwarding can take another polling interval to change. Use **Action** to check DNS forwarding.

Use **Enable hotspot saver** to pause or resume capping. The setting survives reboot. After you pause, the monitor restores its caps on the next poll when it can do so safely. Resuming while the hotspot is already on lets the monitor apply caps on the next poll. **CPU undervolt** shows **No offset applied** when the module reports zero and **Unavailable** if the WebUI cannot read the offset.

The WebUI shows the current maximum for each CPU policy. Only **Capped** rows are highlighted. Tap **Action** to see the target and any verified saved maximum in kHz.

| Policy state | Meaning |
| --- | --- |
| **Capped** | The limit matches the target and the saver has a valid saved maximum from this boot. |
| **Stricter limit** | The current limit is lower than the target. The saver keeps the saved maximum and leaves the lower limit alone. |
| **Superseded** | The current limit is higher than the target. On restoration the saver discards its saved record without changing that limit. |
| **Unowned** | The record is missing, invalid or from an earlier boot. A matching frequency alone cannot establish ownership. |
| **Unavailable** | The limit or ownership could not be verified. A readable current limit stays visible. |

When the saver is paused, the hotspot is down or unreadable, or the module is disabled, **Capped** and **Stricter limit** policies count toward pending restoration. The monitor retries every 15 seconds while running and enabled. If the monitor is offline or the module is disabled, the status explains that automatic retries are unavailable. Confirming a switch change and restoring CPU limits can happen at different times.

The WebUI uses locally bundled [Google Material Symbols](https://developers.google.com/fonts/docs/material_symbols) under the [Apache 2.0 license](module/webroot/material-symbols-LICENSE.txt).

Action is read-only. It shows the hotspot state, current and target limits, any saved maximum, DNS fix status, and battery temperature and charge level when available. You can run the same check over ADB from a computer with USB debugging enabled and root access granted to the ADB shell.

```sh
adb shell "su -c 'sh /data/adb/modules/k60e_hotspot_saver/action.sh'"
```

To remove the module, turn off the hotspot and wait one polling interval. Then remove it in SukiSU Manager and reboot.

## How it works

SukiSU starts the Rust monitor after boot. A file lock allows one monitor per module directory. The monitor checks the low bit (`IFF_UP`) in `/sys/class/net/ap0/flags` while the phone is awake. It polls every 15 seconds while waiting for the hotspot or when the saver is paused, and every second while the hotspot and saver are both on. The interface stays present when the hotspot is off, and its operational state can be `unknown`. Any service that brings `ap0` up can trigger the caps, even with zero connected clients. [Boot launcher](module/boot-completed.sh) · [Monitor](src/main.rs)

The stock maxima are approximate readings from the test device. The table uses GHz for both columns. CPUFreq takes values in kHz, so the module writes a 1.5 GHz cap as `1500000`.

| CPU policy | WebUI core group | Stock maximum | Hotspot cap |
| --- | --- | ---: | ---: |
| `policy0` | Efficiency cores (0–3) | 2.0 GHz | 1.5 GHz |
| `policy4` | Performance cores (4–6) | 3.0 GHz | 1.8 GHz |
| `policy7` | Prime core (7) | 3.1 GHz | 1.9 GHz |

1. **Apply the caps.** On each active poll, the monitor checks each policy independently. It requires `mtk-cpufreq-hw`, a current maximum equal to the hardware maximum, and a cap listed in `scaling_available_frequencies` that is below that maximum and at or above `scaling_min_freq`. A reset to the hardware maximum makes the policy eligible again on the next poll.
2. **Save before writing.** For each eligible policy, the monitor records the original maximum, the cap, and the current boot ID in the module's `.state` directory. It rechecks `scaling_max_freq` before writing the cap.
3. **Restore when the hotspot goes down or the saver is paused.** The monitor restores a valid saved maximum from the current boot if the current limit still matches its cap. If the current limit is lower, it leaves that limit in place and retries while the hotspot is down or the saver is paused. If the current limit is higher, it drops the saved record and keeps the newer limit. It also attempts restoration on exit when the module is disabled or marked for removal, or when it receives `SIGHUP`, `SIGINT`, or `SIGTERM`. [CPUFreq logic](src/power.rs)

The CPU saver uses stock frequency steps and writes only `scaling_max_freq`. The CPU governor can still pick lower speeds, and Android thermal management can still impose stricter limits. The saver leaves CPU voltages untouched.

## Possible conflicts with other modules

- **CPU tuners, performance profiles, and battery savers** can write the same CPUFreq limits. Hotspot Saver leaves limits below the hardware maximum in place. A minimum above the target also prevents the cap. The MediaTek Power HAL can briefly reset the caps to the hardware maximum between polls.
- **Tuners that set the same cap** are harder to distinguish. If a second tuner sets the same value, Hotspot Saver can interpret it as its own cap and restore the saved maximum when the hotspot turns off. Use one module to manage CPU frequency limits during tethering.
- **Hotspot or Wi-Fi modules** can affect detection if they bring `ap0` up for another purpose or move tethering to a different interface. To check the interface when Action reports `down` or `unavailable`, run `adb shell ip link show ap0`.

## Build

Install Git and Rust 1.89 or newer through rustup. The WebUI tests use Node.js 20 or newer with no additional packages. Run these commands from the root of a Git checkout in a POSIX shell. On Windows, use Git Bash or MSYS2.

```sh
rustup target add aarch64-unknown-linux-musl
cargo test --locked --workspace
node --test tests/webui.test.js
sh tests/power.sh
sh tests/dns.sh
cargo run --locked -p packager
(cd dist && sha256sum -c -- *.sha256)
```

The Rust packager uses the bundled `rust-lld` linker to build a static ARM64 executable without an Android NDK. It writes the installable ZIP and its `.zip.sha256` checksum to `dist/`. The ZIP filename uses the numeric module version and the first seven characters of the current Git commit hash, even when the working tree has local edits. [Packager](tools/packager/src/main.rs)
