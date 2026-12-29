#!/system/bin/sh
MODDIR=${0%/*}
. "$MODDIR/hotspot.sh" || exit 1
dns_tools_available || exit 0
cleanup
