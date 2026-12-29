#!/system/bin/sh

MODDIR=${0%/*}
"$MODDIR/hotspot-saver" status || exit 1
. "$MODDIR/hotspot.sh" || exit 1
dns_status
