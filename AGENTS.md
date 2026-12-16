# Working on K60E Hotspot Saver

## Scope

This is a script-only SukiSU module for the Redmi K60E. Keep the module ID `k60e_hotspot_saver` stable across upgrades. The reference device reports vendor device `rembrandt`, Android 16, kernel 5.10.226, CPU driver `mtk-cpufreq-hw` and Wi-Fi AP `ap0`. Recheck these assumptions before supporting another ROM or kernel.

- `module/customize.sh` checks compatibility at install time. `module/boot-completed.sh` owns the monitor, lock and exit handling. Keep `module/action.sh` read-only.
- `module/power.sh` owns detection, limits and restoration. Use BusyBox ash-compatible shell with LF endings. Frequencies are in kHz. The AP interface persists when down, and its operational state can be unknown. Check the low bit of its flags.
- Keep CPU writes scoped to hotspot sessions. Validate the driver, supported steps and bounds. Respect existing limits, save state before writes, and never restore a stale boot's values. Preserve Android thermal management, networking and other root modules.
- The observed EEM table shows voltage data. Its presence does not establish a supported offset interface. Avoid unverified voltage or debug writes.

## Verification

Run from the repository root in a POSIX shell. On Windows, Git Bash or MSYS2 can run the shell tests. Set `TMPDIR="$PWD"` for the test command if the default temporary directory is unavailable.

```sh
for file in module/*.sh tests/*.sh; do sh -n "$file" || exit 1; done
shellcheck -s sh -x -P module module/*.sh tests/*.sh
sh tests/power.sh
busybox sh tests/power.sh
python3 tools/build.py
(cd dist && sha256sum -c *.sha256)
actionlint .github/workflows/module.yml
```

Tests use temporary fixture files. Add regression cases for detector, ownership and restoration changes. For device checks, start with `adb devices -l`, vendor properties, `/sys/class/net/ap0/flags` and CPUFreq reads. Keep automated testing off live CPU controls. Separate simulated results from measured hotspot performance. Avoid committing device identifiers, network details or raw dumps.

## Commit messages

Follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/) for every commit. Use `<type>: <description>` or `<type>(<scope>): <description>`. Choose a type that describes the change, such as `feat`, `fix`, `docs`, `test` or `ci`. For example, `fix(power): preserve existing CPU limits`.

## Packaging and releases

Update the allowlist in `tools/build.py` when adding runtime files. Keep the ZIP root flat and exclude tests and local state. Update README instructions and the frequency table when behavior changes. Increment both version fields for releases. The workflow publishes only on matching version tag pushes. Keep write permission scoped to the release job.
