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
