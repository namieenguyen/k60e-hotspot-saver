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

ip_available() {
    [ -x /system/bin/ip ]
}

firewall_available() {
    [ -x /system/bin/iptables ]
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

# Compute the saved preference, blockers and desired gateway together. A
# standalone conflict is independent of both the preference and actual rules.
dns_intent() {
    preference=off
    [ ! -f "$MODDIR/.dns-enabled" ] || preference=on
    conflict=no
    if standalone_enabled; then conflict=yes; fi
    wanted=
    reason=
    if [ ! -f "$MODDIR/module.prop" ] || [ -f "$MODDIR/disable" ] || [ -f "$MODDIR/remove" ]; then
        reason="Module disabled or pending removal."
    elif [ "$preference" = on ] && [ "$conflict" = no ]; then
        if ! ip_available; then
            reason="Android ip unavailable."
        elif ! firewall_available; then
            reason="Android iptables unavailable."
        else
            if [ -d "/sys/class/net/$IFACE" ]; then wanted=$(gateway); fi
            if [ -z "$wanted" ]; then reason="Waiting for an ap0 IPv4 gateway."; fi
        fi
    fi
}

# A failed per-chain lookup alone cannot distinguish absence from a permission
# error. Inspect one successful listing and never print the rest of NAT.
# With a gateway, check both protocols. Without one, count hooks for removal.
firewall_state() {
    firewall_available || return 1
    listing=$(nat -S 2>/dev/null) || return 1
    printf '%s\n' "$listing" | awk -v chain="$CHAIN" -v iface="$IFACE" \
        -v gateway="${1:-}" -v resolver="$RESOLVER" '
        $1 == "-P" && $2 == "PREROUTING" && NF == 3 { table = 1 }
        $1 == "-N" && $2 == chain { exists = 1 }
        $1 == "-A" && $NF == chain {
            if ($2 == "PREROUTING" && $3 == "-i" && $4 == iface &&
                $5 == "-j" && NF == 6) hooks++
            else foreign = 1
        }
        $1 == "-A" && $2 == chain {
            rules = 1
            if (gateway == "") next
            # iptables -S makes implicit protocol matches explicit.
            sub(/ -m (tcp|udp) /, " ")
            if (NF != 12 || $3 != "-d" || $5 != "-p" || $7 != "--dport" ||
                $9 != "-j" || $10 != "DNAT" || $11 != "--to-destination") {
                unfamiliar = 1
                next
            }
            if (($4 == gateway "/32" || $4 == gateway) && $8 == 53 &&
                $12 == resolver ":53") found[$6] = 1
        }
        END {
            if (!table || foreign || unfamiliar || (!exists && (hooks || rules))) exit 1
            if (!exists) print "off"
            else if (!hooks) print "detached"
            else if (gateway == "") print hooks
            else if (found["udp"] && found["tcp"]) print "ready"
            else print "missing"
        }'
}

cleanup() {
    # Count exact hooks up front so even a competing writer cannot keep
    # shutdown in an unbounded delete loop. Recheck before flushing.
    remaining=$(firewall_state) || return 1
    case "$remaining" in
        off) return 0 ;;
        detached) ;;
        [0-9]*)
            while [ "$remaining" -gt 0 ]; do
                hook -D || return 1
                remaining=$((remaining - 1))
            done
            [ "$(firewall_state)" = detached ] || return 1
            ;;
        *) return 1 ;;
    esac
    nat -F "$CHAIN" && nat -X "$CHAIN" && [ "$(firewall_state)" = off ]
}

final_cleanup() {
    for attempt in 1 2 3; do
        if cleanup; then return 0; fi
        if [ "$attempt" -lt 3 ]; then sleep 1; fi
    done
    echo "K60E Hotspot DNS: could not verify cleanup." >&2
    return 1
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

ensure_rules() {
    observed=$(firewall_state "$1") || return 1
    case "$observed" in
        ready) return 0 ;;
        off|detached|missing) apply_rules "$1" ;;
        *) return 1 ;;
    esac
}

dns_status() {
    dns_intent
    echo "Hotspot DNS preference: $preference"
    if [ "$conflict" = yes ]; then
        echo "Standalone DNS conflict. Remove the standalone DNS module and reboot to use this fix."
    fi
    if [ -n "$reason" ]; then echo "$reason"; fi
    observed=$(firewall_state "$wanted") || observed=unknown
    if [ -z "$wanted" ]; then
        case "$observed" in
            off) echo "Hotspot DNS fix: Off. Hook and private chain absent." ;;
            detached) echo "Hotspot DNS fix: Partially cleaned. Hook detached, private chain remains." ;;
            [0-9]*) echo "Hotspot DNS fix: Cleanup pending. Client DNS queries may still be forwarded." ;;
            *) echo "Hotspot DNS fix: Unknown. Could not verify cleanup." ;;
        esac
        echo "Existing connections may retain earlier DNS redirects until they expire."
    elif [ "$observed" = unknown ]; then
        echo "Hotspot DNS fix: Unknown. Could not verify firewall rules."
    elif [ "$observed" = ready ]; then
        echo "Hotspot DNS fix: $wanted:53 -> $RESOLVER:53 (plain DNS)"
        echo "Counters show new connections, not every DNS query."
        nat -nvxL "$CHAIN" || echo "Connection counters unavailable."
    else
        echo "Hotspot DNS fix: rules missing for $wanted. Allow 30 seconds for repair."
    fi
}
