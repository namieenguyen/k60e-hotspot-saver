#!/bin/sh
# Exercise the SukiSU scripts in a temporary module with a simulated firewall.
set -eu
# Keep child launchers under the same shell when run by BusyBox ash.
run_script() {
    case "$(readlink "/proc/$$/exe" 2>/dev/null || :)" in
        *busybox*) busybox sh "$@" ;;
        *) sh "$@" ;;
    esac
}
cd "$(dirname "$0")/.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/k60e-dns.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/module"
cp module/*.sh module/module.prop "$tmp/module/"
cd "$tmp/module"
sed -e 's|/system/bin/iptables |fake_nat |g' -e 's|/system/bin/ip |fake_ip |g' -e 's|/sys/class/net/|./net/|' hotspot.sh > lib
mv lib hotspot.sh
touch fake_ip fake_nat
chmod 755 fake_ip fake_nat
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
retry_wait() {
    [ "$1" = 1 ] || fail "unexpected retry delay"
    echo retry >> waits
    if [ -e transient ]; then rm -f transient locked; fi
}
sleep() { retry_wait "$@"; }
fake_ip() {
    [ "$*" = '-4 addr show dev ap0' ] || return 1
    echo "31: ap0: <BROADCAST,MULTICAST,$flags> mtu 1500 state UNKNOWN"
    [ -z "$addr" ] || echo "    inet $addr/24 scope global ap0"
}
fake_nat() {
    [ "$1 $2 $3 $4" = "-w 3 -t nat" ] || fail "wrong table"
    shift 4
    if [ "$1" = -S ]; then
        [ "$#" = 1 ] || fail "unexpected listing"
        echo read >> reads
        [ ! -e locked ] || return 4
        [ ! -e malformed ] || return 0
        echo "-P PREROUTING ACCEPT"
        [ ! -e denied ] || return 1
        [ ! -e unexpected ] || return 3
        if [ -f "$CHAIN" ]; then echo "-N $CHAIN"; fi
        sed 's/^/-A PREROUTING /' PREROUTING
        if [ -f "$CHAIN" ]; then
            sed -e "s/^/-A $CHAIN /" -e 's/-p udp /-p udp -m udp /' -e 's/-p tcp /-p tcp -m tcp /' "$CHAIN"
        fi
        return 0
    fi
    op=$1 name=$2
    shift 2
    case "$name" in PREROUTING|K60E_SAVER_DNS) ;; *) fail "unexpected chain $name" ;; esac
    if [ "$name" = PREROUTING ]; then
        case "$op" in
            -D|-A) [ "$*" = '-i ap0 -j K60E_SAVER_DNS' ] || fail "unsafe hook" ;;
            *) fail "unsafe shared-chain change" ;;
        esac
    fi
    if [ "$op" != -nvxL ]; then echo "$op" >> writes; fi
    case "$op" in
        -N) [ ! -f "$name" ] || return 1; : > "$name" ;;
        -F) ! grep -q K60E_SAVER_DNS PREROUTING || fail "flush before detach"
            [ ! -e deny_flush ] || return 1
            : > "$name" ;;
        -X) [ ! -s "$name" ] && rm "$name" ;;
        -D) [ ! -e hook_locked ] || return 4
            awk -v exact="$*" '!removed && $0 == exact { removed=1; next } { print }
                END { if (!removed) exit 1 }' "$name" > pending || return 1
            mv pending "$name" ;;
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

check_action() {
    : > writes
    output=$(run_script ./action.sh) || fail "Action failed"
    [ ! -s writes ] || fail "Action changed NAT"
    for expected in "CPU status" "$@"; do
        echo "$output" | grep -Fq "$expected" || fail "missing $expected in $output"
    done
}

: > .dns-enabled
check_action "preference: on" "192.0.2.1:53 -> 1.1.1.1:53" "udp --dport 53"
ensure_rules "$addr"
[ ! -s writes ] || fail "healthy rules replaced"
echo "unrecognized rule" >> "$CHAIN"
check_action "fix: Unknown"
if ensure_rules "$addr"; then fail "unrecognized listing accepted"; fi
[ ! -s writes ] || fail "unrecognized rules replaced"
sed -n '1p' "$CHAIN" > first
mv first "$CHAIN"
check_action "rules missing"
ensure_rules "$addr"
check_active
for error in locked denied unexpected malformed; do
    : > "$error"
    check_action "fix: Unknown"
    if ensure_rules "$addr"; then fail "unverified rules accepted"; fi
    [ ! -s writes ] || fail "inspection failure caused repair"
    rm .dns-enabled
    check_action "preference: off" "fix: Unknown"
    if cleanup; then fail "unverified cleanup"; fi
    [ ! -s writes ] || fail "inspection failure caused cleanup"
    rm "$error"
    : > .dns-enabled
    check_active
done
chmod 644 fake_nat
check_action "iptables unavailable" "fix: Unknown"
chmod 755 fake_nat
mkdir "$STANDALONE"
: > "$STANDALONE/module.prop"
check_action "Standalone DNS conflict" "preference: on" "Cleanup pending"
rm "$STANDALONE/module.prop"
rmdir "$STANDALONE"
rm .dns-enabled
check_action "preference: off" "Cleanup pending" "may still be forwarded"
echo "-i other -j $CHAIN" >> PREROUTING
check_action "fix: Unknown"
if cleanup; then fail "cleaned a chain referenced by another interface"; fi
[ ! -s writes ] || fail "modified foreign hook"
sed '$d' PREROUTING > original
mv original PREROUTING
hook -A
: > deny_flush
if cleanup; then fail "partial cleanup accepted"; fi
[ "$(grep -c '^-D$' writes)" = 2 ] || fail "duplicate hooks not removed"
check_action "Partially cleaned" "Existing connections"
rm deny_flush
cleanup
check_empty
check_action "preference: off" "fix: Off" "Existing connections"
echo "PASS: read-only Action, all cleanup states, inspection errors and duplicate hooks"

apply_rules "$addr"
chmod 644 fake_ip
: > .dns-enabled
check_action "Android ip unavailable" "Cleanup pending"
: > locked
: > reads
: > waits
if run_script ./uninstall.sh 2> log; then fail "uninstall ignored persistent lock"; fi
[ "$(wc -l < reads)" -eq 3 ] && [ "$(wc -l < waits)" -eq 2 ] || fail "uninstall retry bound"
check_active
: > transient
: > waits
run_script ./uninstall.sh
[ "$(wc -l < waits)" -eq 1 ] || fail "uninstall retry after success"
check_empty
chmod 755 fake_ip
rm .dns-enabled
echo "PASS: bounded uninstall retries and cleanup without ip"

cat >> hotspot.sh <<'SIM'
tick=0
sleep() {
    if [ "$1" = 1 ]; then
        retry_wait "$1"
        return
    fi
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
        19) check_active; : > locked; : > writes; : > reads ;;
        29) check_active; [ -s reads ] && [ ! -s writes ] || fail "expected only a readiness check"
            rm locked .dns-enabled; : > hook_locked ;;
        30) check_active; [ "$1" = 3 ] || fail "cleanup retry interval"; rm hook_locked ;;
        31) check_empty; [ "$1" = 15 ] || fail "idle interval"; : > .dns-enabled ;;
        32) check_active; mkdir "$STANDALONE"; : > "$STANDALONE/module.prop" ;;
        33) check_empty; : > "$STANDALONE/disable" ;;
        34) check_active; chmod 644 fake_ip ;;
        35) check_empty; chmod 755 fake_ip ;;
        36) check_active; : > locked; : > transient; : > waits; : > remove ;;
        37) fail "service ignored removal" ;;
    esac
}
SIM
if vendor=other run_script ./service.sh; then fail "unsupported device accepted"; fi
run_script ./service.sh
[ "$(wc -l < waits)" -eq 1 ] || fail "shutdown retry"
check_empty
: > locked
: > reads
: > waits
run_script ./service.sh 2> log || :
[ "$(wc -l < reads)" -eq 3 ] && [ "$(wc -l < waits)" -eq 2 ] || fail "shutdown retry bound"
grep -q 'could not verify cleanup' log || fail "missing cleanup warning"
echo "PASS: opt-in, CPU independence, gateway changes, NAT repair, conflict and removal"
