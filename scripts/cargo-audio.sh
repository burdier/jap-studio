#!/usr/bin/env bash
# Keep compilers and the linker off performance cores during playback.
# Only this invocation of Cargo and its children inherit these settings.
set -euo pipefail

prefix=()
jobs=3
if [[ ${JAP_AUDIO_REHEARSAL:-0} == 1 ]]; then
    jobs=1
fi
if command -v nice >/dev/null; then
    prefix+=(nice -n 12)
fi
pmu=/sys/bus/event_source/devices
online=/sys/devices/system/cpu/online
if [[ -r $pmu/cpu_atom/cpus && -r $pmu/cpu_core/cpus && -r $online && -r /proc/self/status ]] &&
    command -v taskset >/dev/null; then
    # Never widen a user-supplied mask or pin a non-hybrid machine.
    allowed=$(awk '$1 == "Cpus_allowed_list:" {print $2}' /proc/self/status)
    efficient=$(<"$pmu/cpu_atom/cpus")
    fast=$(<"$pmu/cpu_core/cpus")
    if [[ $allowed == "$(<"$online")" && -n $fast && -n $efficient && $fast != "$efficient" ]] &&
        taskset -c "$efficient" true 2>/dev/null; then
        # One Cargo job may still run parallel codegen. Bound all children
        # to one efficiency CPU when rehearsing a CPU-heavy live set.
        if ((jobs == 1)); then
            last=${efficient##*,}
            last=${last##*-}
            if [[ $last =~ ^[0-9]+$ ]] && taskset -c "$last" true 2>/dev/null; then
                efficient=$last
            fi
        fi
        prefix+=(taskset -c "$efficient")
    fi
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$jobs}"
exec "${prefix[@]}" cargo "$@"
