#!/system/bin/sh

MODDIR=${0%/*}
[ "$(getprop ro.product.vendor.device)" = rembrandt ] || exit 0
. "$MODDIR/power.sh"
[ -n "$boot_id" ] || exit 1

monitor() {
    umask 077
    mkdir -p "$state_dir" || exit 1
    exec 9>"$state_dir/lock"
    flock -n 9 || exit 1
    trap 'restore_all' EXIT
    trap 'exit 0' HUP INT TERM
    active=no
    while [ -f "$MODDIR/module.prop" ] &&
        [ ! -e "$MODDIR/disable" ] && [ ! -e "$MODDIR/remove" ]; do
        update_limits
        sleep 15
    done
}

monitor </dev/null >/dev/null 2>&1 &
