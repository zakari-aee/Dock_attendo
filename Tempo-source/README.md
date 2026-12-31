# Tempo

A small Rust dock for a 42 workstation. It reads the current desktop login and the intervals in `/run/42-lock/seat0.json`. No account, API token or network connection is needed.

## Run on Ubuntu

Download the x86-64 AppImage. In the folder where you saved it, run

```sh
chmod +x Tempo-x86_64.AppImage
nohup ./Tempo-x86_64.AppImage --appimage-extract-and-run > "$HOME/tempo.log" 2>&1 &
```

This works in Bash, Zsh and Fish. The extract-and-run option lets you launch without FUSE or sudo. On a computer with working FUSE, you can also launch the executable directly.

1. Move the pointer to the bottom center of the primary monitor. A small handle expands to about 20 × 10 mm. The dock uses the physical width reported by the monitor, with a 76 × 38 pixel fallback.
2. Click the timer to open a large clock. The thin ring follows the seconds. The clock shows hours, minutes and seconds. The compact timer and summary cards round to the nearest minute, like the Python script.
3. Select **Set Intra time** or press **I**. Type today's Intra total **including locks**, such as `08:30` or `0830`. Use the arrows to adjust, then press Enter. You can change the value at any time or select **Use automatic time**.
4. Press Escape to leave the editor or close the panel. Clicking the background also closes the panel. Double-click the power icon to quit. Launching Tempo again opens the existing panel.
5. To launch automatically, keep the executable in a stable location and switch on **Start at login**. Switch it off before moving the file. The switch creates or removes Tempo's own entry under `$XDG_CONFIG_HOME/autostart`, normally `~/.config/autostart/tempo-dock.desktop`.

## Which time is shown?

| Mode | Total | Locks subtracted |
| --- | --- | --- |
| Automatic | Time since the current graphical login, limited to today | Only locks overlapping that same period |
| Intra | Today's entered HH:MM plus time elapsed since saving | All recorded intervals overlapping today |
| No verified login | Time since the app started, labeled as such | Only intervals during that period |
| Lock file unavailable | Unadjusted total, shown with a blue dot | None. The Locked card says Unavailable |

The seat file supplies lock intervals. You must supply the Intra total to reproduce a specific Intra reading. Tempo does not access the Intra website. Missing lock history from other machines cannot be inferred.

The Intra calculation follows the supplied script. Each interval is clipped to the two local midnights. An open interval ending in `null` runs up to the current moment, which pauses working time. The difference cannot fall below zero. The app uses the computer's local time zone and resets its daily calculation at midnight. Intra totals saved in the panel are remembered within the same verified desktop session if `XDG_RUNTIME_DIR` is available. No lock history is saved by Tempo.

For a one-time calculation with your original HH:MM input, run

```sh
./Tempo-x86_64.AppImage --appimage-extract-and-run --status --intra 08:30
```

To start with the panel open, run

```sh
./Tempo-x86_64.AppImage --appimage-extract-and-run --show
```

To quit from a terminal, run

```sh
./Tempo-x86_64.AppImage --appimage-extract-and-run --quit
```

## Desktop support

- The target is 64-bit Ubuntu with X11, Cairo, FreeType, Xext and RandR. The timer uses Rust and draws with native Cairo and bundled Inter fonts. No browser or Python interpreter is required at runtime.
- On X11 the blur uses a temporary downsampled desktop image in memory only. Add `--no-blur` to skip screen capture. On Wayland, Tempo needs XWayland and uses dimming. Window positioning and edge access depend on the compositor. A native Wayland-only desktop is unsupported.
- If the dock is too small or too big, quit it first and add `--scale 1.25` or `--scale 0.9` to the launch command. Add `--reduced-motion` to skip animation.
- The login helper checks the graphical session through loginctl and then the display entry in who. If the seat JSON is missing, unreadable, invalid, or reports another user's UID, Tempo does not present an adjusted total. It opens the seat file read-only.
- If the executable cannot run from a network share, move it to an executable local directory. If launch fails, run in the foreground and inspect the output. The command above redirects diagnostic output to `~/tempo.log`.

## Build from source

Use Rust 1.88 or newer, Cargo, a C linker, the desktop runtime libraries, and squashfs-tools for packaging. To build and test the binary, run

```sh
cargo build --release --locked
cargo test --locked
python3 tests/compare.py target/release/tempo-dock
```

To make an AppImage, run

```sh
./packaging/package.sh
```

The packaging script fetches the x86-64 Type 2 AppImage runtime and checks its pinned SHA-256. If that release changes or you are offline, set `RUNTIME` to the absolute path of a verified local runtime. Build on the oldest desktop ABI you plan to support. This release was linked with a glibc 2.31 sysroot.

The optional test below drives a **disposable X11 display**. It simulates a login, enters a sample Intra time, checks the autostart switch in a temporary config folder, closes the panel and quits the application. It requires Xvfb and xdotool.

```sh
xvfb-run -a -s '-screen 0 1440x900x24' ./tests/desktop.sh
```

The comparison test uses 100 generated cases in four time zones, including Africa/Casablanca. It also checks malformed files and verifies that the test data stays unchanged. The original seat file is never modified. See `assets/Inter-LICENSE.txt` and `packaging/NOTICES.txt` for third-party notices.
