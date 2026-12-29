#!/system/bin/sh

# Sourced by the module installer.
[ "$(getprop ro.product.vendor.device)" = rembrandt ] ||
    abort "K60E Hotspot Saver requires ro.product.vendor.device=rembrandt."
[ "$(getprop ro.product.cpu.abi)" = arm64-v8a ] ||
    abort "K60E Hotspot Saver requires ARM64 Android."

for n in 0 4 7; do
    dir=/sys/devices/system/cpu/cpufreq/policy$n
    [ "$(cat "$dir/scaling_driver")" = mtk-cpufreq-hw ] &&
        [ -r "$dir/scaling_available_frequencies" ] &&
        [ -w "$dir/scaling_max_freq" ] ||
        abort "Unsupported CPU policy $n. Check the kernel and root access."
done

set_perm "$MODPATH/module.prop" 0 0 0644
for script in "$MODPATH"/*.sh; do
    set_perm "$script" 0 0 0755
done
set_perm "$MODPATH/hotspot-saver" 0 0 0755
"$MODPATH/hotspot-saver" status >/dev/null ||
    abort "Cannot run the ARM64 hotspot-saver executable."
ui_print "- After reboot, open the module WebUI or tap Action to check status."
ui_print "- Uses stock CPU frequency steps. No voltage table changes."
if [ -x /system/bin/ip ] && [ -x /system/bin/iptables ]; then
    ui_print "- Optional DNS fix forwards ap0 gateway IPv4 DNS (UDP/TCP 53)"
    ui_print "  to Cloudflare 1.1.1.1 in plaintext. Enable it in the WebUI."
    ui_print "- Remove the standalone K60E Hotspot DNS Fix before use."
else
    ui_print "- Optional DNS fix unavailable without Android ip and iptables."
fi
