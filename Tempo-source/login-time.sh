#!/bin/sh
# Print the start of this desktop login as Unix seconds. Never substitute boot time.
set -u
export LC_ALL=C
now=$(date +%s) || exit 1
stamp() {
    [ -n "$1" ] || return 1
    n=$(date --date="$1" +%s 2>/dev/null) || return 1
    [ "$n" -gt 0 ] && [ "$n" -le "$now" ] || return 1
    printf '%s\n' "$n"
    exit 0
}
if command -v loginctl >/dev/null 2>&1; then
    for sid in "${XDG_SESSION_ID:-}" self auto; do
        [ -n "$sid" ] || continue
        # Avoid parsing an arbitrary SSH/TTY session if starting via a user service.
        row=$(loginctl show-session "$sid" -p Timestamp -p Type -p User --no-pager 2>/dev/null) || continue
        kind=$(printf '%s\n' "$row" | sed -n 's/^Type=//p')
        case "$kind" in x11|wayland|mir) ;; *) continue ;; esac
        owner=$(printf '%s\n' "$row" | sed -n 's/^User=//p')
        [ "$owner" = "$(id -u)" ] || continue
        stamp "$(printf '%s\n' "$row" | sed -n 's/^Timestamp=//p')"
    done
fi
# utmp can have entries for multiple terminals. Match the display, never the first terminal.
if [ -n "${DISPLAY:-}" ] && command -v who >/dev/null 2>&1; then
    line=$(who 2>/dev/null | awk -v u="$(id -un)" -v d="${DISPLAY%.*}" \
        '$1==u && ($2==d || ($2 ~ /^tty/ && $5=="(" d ")")) {print $3, $4; exit}')
    stamp "$line"
fi
exit 1
