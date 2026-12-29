#!/bin/sh
# Exercise the SukiSU scripts in a temporary module with a simulated firewall.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/k60e-dns.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/module"
cp module/*.sh module/module.prop "$tmp/module/"
cd "$tmp/module"
sed -e 's|/system/bin/iptables |fake_nat |g' -e 's|/system/bin/ip |fake_ip |g' hotspot.sh > lib
mv lib hotspot.sh
sed 's|/sys/class/net/|./net/|' service.sh > runner
if grep -E '/system/bin/(ip|iptables)' hotspot.sh; then exit 1; fi
mkdir -p net/ap0
cat > hotspot-saver <<'STUB'
#!/bin/sh
[ "$1" = status ] && echo "CPU status"
STUB
chmod 755 hotspot-saver
cat >> hotspot.sh <<'MOCK'
fail() { echo "FAIL: $*" >&2; exit 1; }
getprop() { echo "${vendor:-rembrandt}"; }
dns_tools_available() { return 0; }
fake_ip() {
    [ "$*" = '-4 addr show dev ap0' ] || return 1
    echo "31: ap0: <BROADCAST,MULTICAST,$flags> mtu 1500 state UNKNOWN"
    [ -z "$addr" ] || echo "    inet $addr/24 scope global ap0"
}
fake_nat() {
    [ "$1 $2 $3 $4" = "-w 3 -t nat" ] || fail "wrong table"
    shift 4
    op=$1 name=$2
    shift 2
    case "$name" in PREROUTING|K60E_SAVER_DNS) ;; *) fail "unexpected chain $name" ;; esac
    if [ "$name" = PREROUTING ]; then
        case "$op" in
            -C|-D|-A) [ "$*" = '-i ap0 -j K60E_SAVER_DNS' ] || fail "unsafe hook" ;;
            -S) ;;
            *) fail "unsafe shared-chain change" ;;
        esac
    fi
    case "$op" in -C|-S|-nvxL) ;; *) echo "$op" >> writes ;; esac
    case "$op" in
        -N) [ ! -f "$name" ] || return 1; : > "$name" ;;
        -S) if [ -e locked ] && [ "$name" = "$CHAIN" ]; then return 4; fi
            [ -f "$name" ] ;;
        -F) ! grep -q K60E_SAVER_DNS PREROUTING || fail "flush before detach"
            : > "$name" ;;
        -X) [ ! -s "$name" ] && rm "$name" ;;
        -C) [ ! -e hook_locked ] || return 4
            grep -Fqx -- "$*" "$name" ;;
        -D) grep -Fvx -- "$*" "$name" > pending || :; mv pending "$name" ;;
        -A) case "$*" in *'-p tcp '*) [ ! -e deny_tcp ] || return 1 ;; esac
            if [ "$name" = PREROUTING ]; then check_rules; fi
            echo "$*" >> "$name" ;;
        -nvxL) cat "$name" ;;
        *) fail "unexpected operation $op" ;;
    esac
}
flags=UP,LOWER_UP
addr=192.0.2.1
check_empty() {
    [ ! -f "$CHAIN" ] && [ "$(cat PREROUTING)" = "unrelated" ] || fail "cleanup"
}
check_rules() {
    [ "$(cat "$CHAIN")" = "-d $addr/32 -p udp --dport 53 -j DNAT --to-destination 1.1.1.1:53
-d $addr/32 -p tcp --dport 53 -j DNAT --to-destination 1.1.1.1:53" ] || fail "wrong rule scope"
}
check_active() {
    [ "$(cat PREROUTING)" = "unrelated
-i ap0 -j K60E_SAVER_DNS" ] || fail "wrong or duplicate hook"
    check_rules
}
MOCK
MODDIR=.
. ./hotspot.sh
echo unrelated > PREROUTING
[ ! -e writes ] || fail "sourcing changed NAT"
[ "$(gateway)" = 192.0.2.1 ] || fail "IP parsing"
export flags addr
flags=LOWER_UP
[ -z "$(gateway)" ] || fail "down interface"
flags=UP
for addr in '' invalid 192.0.2.300; do
    [ -z "$(gateway)" ] || fail "invalid address"
done
addr=192.0.2.1
: > deny_tcp
if apply_rules "$addr"; then fail "partial update accepted"; fi
check_empty
rm deny_tcp
apply_rules "$addr"
apply_rules "$addr"
check_active
for lock in locked hook_locked; do
    : > "$lock"
    if cleanup; then fail "locked cleanup succeeded"; fi
    rm "$lock"
    check_active
done
echo "PASS: gateway parsing, rollback, rule scope, lock failure and repeated setup"

: > .dns-enabled
: > writes
output=$(sh ./action.sh)
echo "$output" | grep -q 'CPU status' || fail "missing CPU status"
echo "$output" | grep -q '192.0.2.1:53 -> 1.1.1.1:53' || fail "missing DNS status"
echo "$output" | grep -q 'udp --dport 53' || fail "missing counters"
[ ! -s writes ] || fail "Action changed NAT"
sh ./uninstall.sh
check_empty
rm .dns-enabled
echo "PASS: read-only combined Action and uninstall"

cat >> hotspot.sh <<'SIM'
tick=0
sleep() {
    tick=$((tick + 1))
    case "$tick" in
        1) check_empty; : > .dns-enabled; : > .paused ;;
        2) check_active; addr=198.51.100.1 ;;
        3) check_active; : > disable ;;
        4) check_empty; rm disable ;;
        5) check_active; rmdir net/ap0 ;;
        6) check_empty; mkdir net/ap0 ;;
        7) check_active; addr= ;;
        8) check_empty; addr=192.0.2.1 ;;
        9) check_active; echo unrelated > PREROUTING; rm "$CHAIN" ;;
        19) check_active; rm .dns-enabled ;;
        20) check_empty; : > .dns-enabled; mkdir "$STANDALONE"; : > "$STANDALONE/module.prop" ;;
        21) check_empty; : > "$STANDALONE/disable" ;;
        22) check_active; : > remove ;;
        23) fail "service ignored removal" ;;
    esac
}
SIM
if vendor=other sh ./runner; then fail "unsupported device accepted"; fi
sh ./runner
check_empty
echo "PASS: opt-in, CPU independence, gateway changes, NAT repair, conflict and removal"
