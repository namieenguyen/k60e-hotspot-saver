#!/bin/sh
# Smoke test the SukiSU launchers with a stand-in executable. CPU fixtures
# and the actual state transitions live in src/tests.rs.
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/k60e-test.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
cp module/action.sh module/boot-completed.sh module/hotspot.sh "$tmp/"
cat > "$tmp/hotspot-saver" <<'EOF'
#!/bin/sh
case "$1" in
    status) echo "read-only" ;;
    monitor) touch "${0%/*}/started" ;;
    *) exit 1 ;;
esac
EOF
chmod 755 "$tmp/hotspot-saver"
sh "$tmp/action.sh" > "$tmp/status"
grep -qx read-only "$tmp/status"
grep -q "DNS fix: off" "$tmp/status"
[ ! -e "$tmp/started" ]
sh "$tmp/boot-completed.sh"
for _ in 1 2 3 4 5; do
    if [ -e "$tmp/started" ]; then
        echo "PASS: Action and boot launchers"
        exit 0
    fi
    sleep 1
done
echo "Monitor was not launched" >&2
exit 1
