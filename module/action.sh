#!/system/bin/sh

MODDIR=${0%/*}
exec "$MODDIR/hotspot-saver" status
