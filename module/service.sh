#!/system/bin/sh
MODDIR=${0%/*}
. "$MODDIR/hotspot.sh" || exit 1
[ "$(getprop ro.product.vendor.device)" = rembrandt ] || exit 1

# SukiSU starts service.sh asynchronously. Only this process manages the chain.
trap 'exit 0' HUP INT TERM
trap 'final_cleanup' EXIT
active=unknown
checks=0
while [ -f "$MODDIR/module.prop" ] && [ ! -f "$MODDIR/remove" ]; do
    dns_intent
    if [ -z "$wanted" ]; then
        if [ -n "$active" ] && cleanup; then
            active=
        fi
    elif [ "$wanted" != "$active" ] || [ "$checks" -ge 10 ]; then
        # Android can recreate its NAT table without changing the IP.
        if ensure_rules "$wanted"; then
            active=$wanted
        else
            active=unknown
            echo "K60E Hotspot DNS: could not verify or configure NAT. Retrying." >&2
        fi
        checks=0
    fi
    checks=$((checks + 1))
    if [ "$preference" = off ] && [ -z "$active" ]; then
        sleep 15
    else
        sleep 3
    fi
done
