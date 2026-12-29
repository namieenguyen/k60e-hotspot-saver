#!/system/bin/sh
# Shared by the service, status action and uninstaller. No changes on source.
IFACE=ap0
# Keep ownership separate from the standalone K60E Hotspot DNS Fix.
CHAIN=K60E_SAVER_DNS
RESOLVER=1.1.1.1
STANDALONE="$MODDIR/../k60e_hotspot_dns"

standalone_enabled() {
    [ -f "$STANDALONE/module.prop" ] && [ ! -f "$STANDALONE/disable" ]
}

dns_tools_available() {
    [ -x /system/bin/ip ] && [ -x /system/bin/iptables ]
}

nat() {
    /system/bin/iptables -w 3 -t nat "$@"
}

addresses() {
    /system/bin/ip -4 addr show dev "$IFACE" 2>/dev/null
}

gateway() {
    # ip prints IFF_UP as UP. LOWER_UP alone is insufficient.
    addresses | awk '
        NR == 1 {
            split($0, parts, /[<>]/)
            if (("," parts[2] ",") !~ /,UP,/) exit
        }
        $1 == "inet" && /scope global/ {
            split($2, addr, "/")
            if (split(addr[1], octets, /\./) != 4) exit
            for (i = 1; i <= 4; i++)
                if (octets[i] !~ /^[0-9]+$/ || octets[i] > 255) exit
            print addr[1]
            exit
        }'
}

hook() {
    nat "$1" PREROUTING -i "$IFACE" -j "$CHAIN"
}

dns_rule() {
    nat "$1" "$CHAIN" -d "$2/32" -p "$3" --dport 53 \
        -j DNAT --to-destination "$RESOLVER:53"
}

ready() {
    [ -n "$1" ] && hook -C && dns_rule -C "$1" udp && dns_rule -C "$1" tcp
}

cleanup() {
    nat -S "$CHAIN" >/dev/null 2>&1 || {
        # A timeout on the first lookup warrants a retry even if the lock
        # is released before we check the table.
        [ "$?" -ne 4 ] || return 1
        nat -S PREROUTING >/dev/null || return 1
        return 0
    }
    # Detach every exact hook before flushing our chain. A lock timeout
    # (exit 4) must not be mistaken for an absent hook (exit 1).
    while :; do
        if hook -C 2>/dev/null; then
            hook -D || return 1
        else
            [ "$?" -eq 1 ] || return 1
            break
        fi
    done
    nat -F "$CHAIN" && nat -X "$CHAIN"
}

apply_rules() {
    [ -n "$1" ] || return 1
    cleanup || return 1
    nat -N "$CHAIN" || return 1
    # Attach last so a partial update cannot redirect just one protocol.
    if dns_rule -A "$1" udp && dns_rule -A "$1" tcp && hook -A; then
        return 0
    fi
    cleanup
    return 1
}

dns_status() {
    if [ -f "$MODDIR/disable" ] || [ -f "$MODDIR/remove" ]; then
        echo "Hotspot DNS fix: module disabled or pending removal."
    elif [ ! -f "$MODDIR/.dns-enabled" ]; then
        echo "Hotspot DNS fix: off. Enable it in the WebUI if needed."
    elif standalone_enabled; then
        echo "Hotspot DNS fix: remove the standalone DNS module and reboot."
    elif ! dns_tools_available; then
        echo "Hotspot DNS fix: Android ip or iptables unavailable."
    elif ip=$(gateway) && [ -z "$ip" ]; then
        echo "Hotspot DNS fix: waiting for an ap0 IPv4 gateway."
    elif ready "$ip" 2>/dev/null; then
        echo "Hotspot DNS fix: $ip:53 -> $RESOLVER:53 (plain DNS)"
        echo "Counters show new connections, not every DNS query."
        nat -nvxL "$CHAIN"
    else
        echo "Hotspot DNS fix: rules missing for $ip. Allow 30 seconds for repair."
    fi
}
