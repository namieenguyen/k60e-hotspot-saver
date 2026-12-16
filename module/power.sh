#!/system/bin/sh

cpu_root=/sys/devices/system/cpu/cpufreq
ap_flags=/sys/class/net/ap0/flags
state_dir=$MODDIR/.state
boot_id=$(cat /proc/sys/kernel/random/boot_id 2>/dev/null) || boot_id=

# All frequencies in kHz. Use only exact steps advertised by this driver.
select_policy() {
    case "$1" in
        0) target=1500000 ;;
        4) target=1800000 ;;
        7) target=1900000 ;;
        *) return 1 ;;
    esac
    policy=$cpu_root/policy$1
    max_file=$policy/scaling_max_freq
    record=$state_dir/policy$1
}

hotspot_up() {
    # ap0 exists while idle, and operstate can be unknown in AP mode.
    # The low bit of the hexadecimal flags is IFF_UP.
    IFS= read -r flags 2>/dev/null < "$ap_flags" || return 1
    case "${flags#0x}" in
        *[!0-9a-fA-F]*) return 1 ;;
    esac
    case "$flags" in
        0x*[13579bBdDfF]) return 0 ;;
        *) return 1 ;;
    esac
}

positive_number() {
    case "$1" in
        ''|*[!0-9]*|0*) return 1 ;;
        *) return 0 ;;
    esac
}

read_policy() {
    read -r driver < "$policy/scaling_driver" &&
        [ "$driver" = mtk-cpufreq-hw ] &&
        read -r maximum < "$max_file" &&
        read -r hardware < "$policy/cpuinfo_max_freq" &&
        positive_number "$maximum" && positive_number "$hardware"
}

owned() {
    [ -f "$record" ] && read -r saved_boot original saved_target < "$record" &&
        [ "$saved_boot" = "$boot_id" ] && [ "$saved_target" = "$target" ] &&
        [ "$original" = "$hardware" ]
}

cap_policy() {
    read_policy || return 0
    # An effective max below the hardware max may hide someone else's request.
    [ "$maximum" = "$hardware" ] && [ "$target" -lt "$maximum" ] || return 0
    read -r minimum < "$policy/scaling_min_freq" &&
        positive_number "$minimum" && [ "$minimum" -le "$target" ] || return 0
    read -r steps < "$policy/scaling_available_frequencies" || return 0
    case " $steps " in
        *" $target "*) ;;
        *) return 0 ;;
    esac

    # Record ownership before writing so a restarted monitor can recover.
    printf '%s %s %s\n' "$boot_id" "$maximum" "$target" > "$record.tmp" &&
        mv -f "$record.tmp" "$record" || return 1
    if ! printf '%s\n' "$target" > "$max_file"; then
        rm -f "$record"
        return 1
    fi
}

restore_policy() {
    [ -f "$record" ] || return 0
    read_policy || return 1
    if ! owned || [ "$maximum" -gt "$target" ]; then
        rm -f "$record"
        return 0
    fi
    # A stricter thermal limit can temporarily mask our cap. Wait it out.
    [ "$maximum" = "$target" ] || return 1
    printf '%s\n' "$original" > "$max_file" || return 1
    rm -f "$record"
}

restore_all() {
    for n in 0 4 7; do
        select_policy "$n"
        restore_policy || :
    done
}

update_limits() {
    if hotspot_up; then
        # Do not continually fight Android's power manager or another tuner.
        if [ "$active" != yes ]; then
            for n in 0 4 7; do
                select_policy "$n"
                cap_policy || :
            done
            active=yes
        fi
    else
        restore_all
        active=no
    fi
}
