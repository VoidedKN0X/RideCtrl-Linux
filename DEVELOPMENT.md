# RideCtrl for Linux phones: development

Notes for building and checking RideCtrl; the user-facing description is in README.md.

Test and debug hooks (`RIDECTRL_*` environment variables, `CTRL_BLUR*`, the frame-time
measurement and any test-only options) exist only in builds with the `testhooks` cargo feature,
which is off by default and never used by `scripts/build-phone.sh --release` or
`scripts/make-release.sh`. Build a test binary with
`scripts/build-phone.sh --release --features testhooks`.

## Build

```sh
scripts/make-sysroot.sh                          # once: the phone's libraries (Alpine aarch64)
scripts/build-phone.sh --release                 # cross-build for the phone
PHONE=user@172.16.42.1 scripts/install-phone.sh  # build and install into the phone's ~/.local
scripts/make-release.sh                          # the release tarball
cargo run                                        # run on this computer for testing
cargo test                                       # the logic: consumption, due dates, backups…
```

For checks next to a running RideCtrl, start with `RIDECTRL_TEST=1` (its own app id,
`com.vknxworks.RideCtrl.Test`, own keyring items, no autostart entry) and `RIDECTRL_DATA=<folder>`;
`RIDECTRL_TAB=tools` and `RIDECTRL_PAGE=you|settings|backup|vehicle:0|…` open screens directly.
`RIDECTRL_TEST_FRAMES=12` scrolls the visible list for 4 s after 12 s and prints the frame times
(`CTRL_BLUR=0` turns the blur behind the tab bar off, `CTRL_BLUR_RADIUS=<dp>` changes its radius).

Translations come from the Android app's strings: `python3 -I scripts/i18n.py table . <RideCtrl>/app/src/main/res`
(with `data/i18n/manual-*.json` for the Linux-only wording).

License: GPL-3.0-only, like RideCtrl. © VKNXWorks

Not possible on Phosh: **Hide in screenshots** and **Hide in recent apps** (apps can't hide
themselves from screenshots or the app switcher there), the Android battery-optimisation advice
("Allow background activity": Linux has no per-app battery limits; RideCtrl keeps running in the
background and starts at login while reminders or automatic backups are on), asking for the
notification permission (Phosh has no per-app permission prompt; notifications can be turned off
per app in Phosh's settings), showing only "RideCtrl reminder" on the lock screen (that's Phosh's
own setting), confirming "Forgot PIN?" with the phone's screen lock (no such prompt for apps),
Android's photo picker and camera app (RideCtrl uses the file chooser and its own camera screen),
the Android Keystore/StrongBox (the data key lives in the keyring, gnome-keyring, instead),
wallpaper colours (Phosh offers apps no Material You colours, so "Colour from wallpaper" works the
tones out from the accent colour chosen in the phone's settings, libadwaita's system accent, the same
way Android does from its own colour), and themed (monochrome) app icons and a tile that
switches with the theme (the desktop icon is the Android icon on its dark tile).

### Long runs and large text (test builds)

`RIDECTRL_TEST_SOAK=5` goes back to the first screen and opens the next tab or screen every 5 s, round and
round (`RIDECTRL_TEST_SOAK_ONLY=a,b` only those steps; `blank` is a plain page to compare with), to watch
memory, threads and file descriptors over 10 minutes. `RIDECTRL_TEST_FONT=1.25` or `CTRL_FONT_SCALE=1.25`
scales text like the system's text size and prints `TEST overflow` lines for anything wider than the
window. `CTRL_TEST_RELEASE=1` reports whether closed screens are freed (release.rs; `=0` keeps their
handlers).

## Releases

Releases are built by GitHub Actions, not on the PC (`.github/workflows/ci.yml`): bump `version` in
`Cargo.toml`, write the release note as the commit message's body, push to main. The tests run first;
then `scripts/make-release.sh` builds the tarball natively on aarch64 in Alpine edge, and the release is
published with the tarball, its SHA-256 and a build attestation.
