#!/bin/sh
set -eu

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/k60e-test.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
MODDIR=$tmp
. ./module/power.sh
cpu_root=$tmp/cpu
ap_flags=$tmp/flags
boot_id=test-boot
active=no
mkdir -p "$state_dir"

fixture() {
    dir=$cpu_root/policy$1
    mkdir -p "$dir"
    echo mtk-cpufreq-hw > "$dir/scaling_driver"
    echo "$2" > "$dir/scaling_max_freq"
    echo "$2" > "$dir/cpuinfo_max_freq"
    echo 500000 > "$dir/scaling_min_freq"
    echo "$2 2000000 1900000 1800000 1500000 500000 " > "$dir/scaling_available_frequencies"
}

expect() {
    actual=$(cat "$cpu_root/policy$1/scaling_max_freq")
    [ "$actual" = "$2" ] || fail "policy$1 max $actual, expected $2"
}

simulate() {
    echo "$1" > "$ap_flags"
    update_limits
}

fixture 0 2000000
fixture 4 3000000
fixture 7 3100000
update_limits
simulate 0x1002
expect 0 2000000
expect 4 3000000
expect 7 3100000
simulate 0x1003
expect 0 1500000
expect 4 1800000
expect 7 1900000
simulate 0x1003
rm "$ap_flags"
update_limits
expect 0 2000000
expect 4 3000000
expect 7 3100000
echo "PASS: AP missing, down, up, repeated poll and teardown"

echo 1700000 > "$cpu_root/policy0/scaling_max_freq"
echo 2000000 > "$cpu_root/policy4/scaling_min_freq"
echo '3100000 11900000 500000' > "$cpu_root/policy7/scaling_available_frequencies"
simulate 0x1
expect 0 1700000
expect 4 3000000
expect 7 3100000
simulate 0x0
expect 0 1700000
echo "PASS: pre-existing cap, high minimum and missing exact step"

fixture 0 2000000
fixture 4 3000000
fixture 7 3100000
simulate 0x1003
echo 1300000 > "$cpu_root/policy0/scaling_max_freq"
echo 2200000 > "$cpu_root/policy4/scaling_max_freq"
simulate 0x1003
expect 0 1300000
expect 4 2200000
simulate 0x1002
expect 0 1300000
expect 4 2200000
expect 7 3100000
echo 1500000 > "$cpu_root/policy0/scaling_max_freq"
update_limits
expect 0 2000000
echo "PASS: external policy changes and delayed thermal recovery"

fixture 4 3000000
simulate 0x1003
active=no
simulate 0x1002
expect 4 3000000
simulate 0x1003
boot_id=another-boot
simulate 0x1002
expect 4 1800000
[ ! -e "$state_dir/policy4" ] || fail "stale state retained"
echo "PASS: same-boot recovery and stale records"

fixture 0 2000000
fixture 4 3000000
fixture 7 3100000
echo other > "$cpu_root/policy0/scaling_driver"
echo unknown > "$cpu_root/policy4/scaling_min_freq"
simulate 0x1003
expect 0 2000000
expect 4 3000000
expect 7 1900000
echo "$boot_id 9999999 1900000" > "$state_dir/policy7"
restore_all
expect 7 1900000
echo "PASS: unsupported driver, invalid minimum and corrupt restore value"
