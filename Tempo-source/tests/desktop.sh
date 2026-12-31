#!/bin/bash
# Run under a fresh, disposable 1440x900 X11 test display with xdotool.
set -euo pipefail
app=$(realpath "${1:-dist/Tempo-x86_64.AppImage}")
base=$(mktemp -d)
trap 'rm -rf "$base"' EXIT
export XDG_CONFIG_HOME=$base/config
export XDG_RUNTIME_DIR=$base
export XDG_SESSION_ID=c314
export APPIMAGE_EXTRACT_AND_RUN=1
export PATH="$base:$PATH"
cat > "$base/loginctl" <<'SCRIPT'
#!/bin/sh
echo "Type=x11"
echo "User=$(id -u)"
echo "Timestamp=$(date -d "@$T0" '+%a %Y-%m-%d %H:%M:%S %z')"
SCRIPT
chmod +x "$base/loginctl"
export TZ=Etc/UTC
export T0=$(date -d '2 hours ago' +%s)
"$app" --status | grep 'Logged in:'
"$app" --scale 1 --reduced-motion >"$base/app.log" 2>&1 &
pid=$!
sleep 2.3
xdotool mousemove 720 899
sleep .2
xdotool click 1
sleep .3
xdotool search --onlyvisible --name '^Tempo Session$'
xdotool mousemove 567 667 click 1
sleep .2
entry="$XDG_CONFIG_HOME/autostart/tempo-dock.desktop"
grep -F -- "$app" "$entry"
grep -F -- "--appimage-extract-and-run" "$entry"
xdotool click 1
sleep .15
test ! -e "$entry"
xdotool mousemove 800 667 click 1
xdotool type 0845
xdotool key Return
sleep .3
"$app" --status | grep 'Intra time:.*8h 45m'
xdotool key Escape
sleep .3
if xdotool search --onlyvisible --name '^Tempo Session$'; then exit 1; fi
"$app" --show
sleep .3
test "$(xdotool search --onlyvisible --name '^Tempo Session$' | wc -l)" -eq 1
xdotool mousemove 202 266 click 1
sleep .25
if xdotool search --onlyvisible --name '^Tempo Session$'; then exit 1; fi
"$app" --quit
wait "$pid"
cat "$base/app.log"
echo 'PASS  hover, click, autostart enable/disable, Intra entry, session cache, Escape, single instance, outside click and exit'
