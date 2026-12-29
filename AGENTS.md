# Working on K60E Hotspot Saver

## Scope

This is a Rust SukiSU module for the Redmi K60E. Keep the module ID `k60e_hotspot_saver` stable across upgrades. The reference device reports vendor device `rembrandt`, ARM64 Android 16, kernel 5.10.226, CPU driver `mtk-cpufreq-hw` and Wi-Fi AP `ap0`. Recheck these assumptions before supporting another ROM or kernel.

- `module/customize.sh` checks compatibility and permissions. Keep `module/boot-completed.sh` and `module/action.sh` as small BusyBox ash launchers with LF endings. Action and the Rust `status` command must remain read-only.
- `src/main.rs` owns the monitor, lock and exit handling. `src/power.rs` owns detection, limits, restoration and reporting. Frequencies are in kHz. The AP interface persists when down, and its operational state can be unknown. Check the low bit of its flags.
- Keep CPU writes scoped to hotspot sessions. Validate the driver, supported steps and bounds. Respect existing limits, save state before writes, and never restore a stale boot's values. Preserve Android thermal management, networking and other root modules.
- The observed EEM table shows voltage data. Its presence does not establish a supported offset interface. Avoid unverified voltage or debug writes.

## Verification

Run from the repository root in a POSIX shell. On Windows, Git Bash or MSYS2 can run the shell tests. Set `TMPDIR="$PWD"` for the test command if the default temporary directory is unavailable.

```sh
rustup target add aarch64-unknown-linux-musl
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node --test tests/webui.test.js
for file in module/*.sh tests/*.sh; do sh -n "$file" || exit 1; done
shellcheck -s sh -x -P module module/*.sh tests/*.sh
sh tests/power.sh
busybox sh tests/power.sh
sh tests/dns.sh
busybox sh tests/dns.sh
cargo run --locked -p packager
(cd dist && sha256sum -c -- *.sha256)
actionlint .github/workflows/module.yml
```

Tests use temporary fixture files. Add regression cases for detector, ownership and restoration changes. For device checks, start with `adb devices -l`, vendor properties, `/sys/class/net/ap0/flags` and CPUFreq reads. Keep automated testing off live CPU controls. Separate simulated results from measured hotspot performance. Avoid committing device identifiers, network details or raw dumps.

## Commit messages

Follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/) for every commit. Use `<type>: <description>` or `<type>(<scope>): <description>`. Choose a type that describes the change, such as `feat`, `fix`, `docs`, `test` or `ci`. For example, `fix(power): preserve existing CPU limits`.

## Packaging and releases

The Rust packager invokes Cargo for a static ARM64 executable with the linker from `.cargo/config.toml`. Update the allowlist in `tools/packager/src/main.rs` when adding runtime files. Keep the ZIP root flat and exclude tests and local state. Name archives `k60e_hotspot_saver-<version>-<short SHA>.zip` using the numeric version and first seven Git commit hash characters. Update README instructions and the frequency table when behavior changes.

Keep Cargo.toml and Cargo.lock in sync with the module version and increment versionCode for releases. A version increase on `main` automatically tags the tested commit and publishes the ZIP and checksum. Matching version tag pushes can also publish. Preserve existing tags and releases. Keep write permission scoped to the release job.
