#!/system/bin/sh

MODDIR=${0%/*}
. "$MODDIR/power.sh"

if hotspot_up; then
    echo "Hotspot interface ap0 is up"
else
    echo "Hotspot interface ap0 is down or unavailable"
fi
for n in 0 4 7; do
    select_policy "$n"
    if ! read_policy; then
        echo "policy$n unavailable or unsupported"
        continue
    fi
    status="no saved limit"
    if owned; then
        status="saved $original"
        [ "$maximum" != "$target" ] || status="capped, $status"
    fi
    echo "policy$n max $maximum kHz (target $target, $status)"
done

battery=/sys/class/power_supply/battery
if read -r temp < "$battery/temp" && positive_number "$temp"; then
    echo "Battery temperature $((temp / 10)).$((temp % 10)) C"
fi
if read -r level < "$battery/capacity"; then
    echo "Battery level $level%"
fi
