#!/system/bin/sh

MODDIR=${0%/*}
umask 077
"$MODDIR/hotspot-saver" monitor </dev/null >/dev/null 2>&1 &
