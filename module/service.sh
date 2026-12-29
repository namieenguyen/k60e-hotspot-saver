#!/system/bin/sh
MODDIR=${0%/*}
. "$MODDIR/hotspot.sh" || exit 1
[ "$(getprop ro.product.vendor.device)" = rembrandt ] || exit 1
dns_tools_available || exit 0

# SukiSU starts service.sh asynchronously. Only this process manages the chain.
trap 'exit 0' HUP INT TERM
trap 'cleanup >/dev/null 2>&1' EXIT
active=unknown
checks=0
while [ -f "$MODDIR/module.prop" ] && [ ! -f "$MODDIR/remove" ]; do
    wanted=
    if [ -f "$MODDIR/.dns-enabled" ] && [ ! -f "$MODDIR/disable" ] &&
        ! standalone_enabled && [ -d "/sys/class/net/$IFACE" ]; then
        wanted=$(gateway)
    fi
    if [ -z "$wanted" ]; then
        if [ -n "$active" ] && cleanup; then
            active=
        fi
    elif [ "$wanted" != "$active" ] || [ "$checks" -ge 10 ]; then
        # Android can recreate its NAT table without changing the IP.
        if ready "$wanted" 2>/dev/null || apply_rules "$wanted"; then
            active=$wanted
        else
            active=unknown
            echo "K60E Hotspot DNS: failed to configure NAT; retrying." >&2
        fi
        checks=0
    fi
    checks=$((checks + 1))
    if [ ! -f "$MODDIR/.dns-enabled" ] && [ -z "$active" ]; then
        sleep 15
    else
        sleep 3
    fi
done
