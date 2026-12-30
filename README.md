# RideCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/RideCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/RideCtrl-Linux/actions/workflows/ci.yml) [![Latest release](https://img.shields.io/github/v/release/VoidedKN0X/RideCtrl-Linux?label=release)](https://github.com/VoidedKN0X/RideCtrl-Linux/releases/latest) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

A native GTK4/libadwaita version of [RideCtrl](https://github.com/VoidedKN0X/RideCtrl), the
offline maintenance, fuel and mod log for your scooter, motorbike or car, for Linux phones
(postmarketOS/Alpine, Phosh). Written in Rust with the Android app's Ctrl Tonal look. No
Android runtime, no emulation, no web view. It never goes online.

## Screenshots

<p><img src="data/screenshots/1-garage.png" width="200" alt="Your garage"> <img src="data/screenshots/2-vehicle.png" width="200" alt="A vehicle at a glance"> <img src="data/screenshots/3-fuel.png" width="200" alt="The fuel log"></p>

## Features

Everything RideCtrl for Android does, on a Linux phone:

- **Works fully offline.** RideCtrl never connects to anything. Everything stays on your phone.
- **Garage** with every vehicle (photo, make/model/year, engine type, plate, hidden VIN/frame
  number, purchase) and the main vehicle as the Pulse ring hero (km left until the next service,
  or the odometer); each vehicle has its own **dashboard**: odometer, next maintenance,
  consumption, cost per km, running cost, last temperature, quick-add for fuel, odometer, service,
  temperature and notes, every log, the specs sheet, costs, parts, premix, the VIN behind a tap and
  the main-vehicle switch.
- **Fuel log** with consumption measured only between full tanks (L/100 km and km/L, or mpg), the
  last, best and worst full-to-full, cost per km, monthly and yearly spend, and charts.
- **Electric vehicles:** a charging log in kWh in place of litres, with consumption between full
  charges (kWh/100 km and km/kWh, or mi/kWh), and the price per kWh at home and at public chargers.
- **Fuel economy charts** over time with the average as a dashed line, per vehicle and for all
  your vehicles side by side, drawn by the app itself (no chart library).
- **Premix calculator** made for the pump: 25:1, 32:1, 40:1, 50:1 or your own ratio, fuel to oil
  in ml and the reverse, remembering each vehicle's ratio and oil.
- **Maintenance** with your own intervals by km and/or time (a 2-stroke and a 4-stroke scooter
  list to start from, every interval blank, so nothing is passed off as a manufacturer figure),
  service records with parts, costs, who did it and photos, and an OK / soon / overdue list.
- **Reminders** as notifications for maintenance (by date, and by km: as soon as a logged
  odometer value reaches the limit, and ahead of time from your average riding) and document
  expiry. With the app lock on they only say "Something is due".
- **Parts inventory** shared by every vehicle, with stock that follows the parts you use and a
  low-stock warning.
- **Mods log** with before and after photos and tuning results, and a **specs sheet** per vehicle
  where every value is yours, with its source.
- **Temperature log** for your gauge, with conditions and setup, a chart, and min/avg/max per
  setup to compare jetting or exhaust changes.
- **Odometer history and trips** (no GPS), with gauge swaps handled.
- **Jetting log** for carburettor engines: main and idle jet, needle clip position, weather and
  plug colour per setting, each with the min/avg/max of your temperature readings from the days it
  was in use.
- **Tyre log:** the tyres you fit (brand, model, size, DOT date code, price) and your pressure and
  tread checks, with the km and age of the tyre that's on, front and rear; tyre prices count in
  your costs.
- **Pre-ride checklists:** your own list per vehicle (or a basic starting list for its engine
  type), ticked off before a ride and saved with the date, with the earlier checks.
- **Documents** (insurance, registration, inspection…) with expiry dates and photos.
- **Costs:** total cost of ownership per vehicle, per category and per year, and cost per km.
- **Yearly report as a PDF**, made on your phone: km ridden, fuel, costs per category, services,
  mods and tyres fitted for a vehicle and a year of your choice.
- **Backup** to one file with every photo, **encrypted** with a password by default (a plain .zip stays
  possible; AES-256-GCM, PBKDF2-HMAC-SHA256 with 600,000 rounds); restore from it; **CSV export** for
  spreadsheets, and **CSV import** of a fuel log from another app or a spreadsheet: you see what would
  be added first, and fills you already have are skipped. The backup files are the Android app's own
  format, so backups move between your Android phone and your Linux phone in both directions.
- **Scheduled local backups:** every day or every week, the same backup file is written by itself
  into a folder you pick (optionally encrypted with a password kept encrypted on the phone),
  keeping only the newest few of its own automatic backups. A backup is written as `….part` and
  gets its real name only once it's complete, and it waits while the battery is low.
- **Launcher shortcuts** (Add fuel, Premix, Temp reading) as actions of the app's icon.
- **Units your way:** km or miles, litres or gallons, °C or °F, and your currency, stored in
  metric so switching never changes your logs. Number fields take a comma or a period.
- **Encrypted on the phone:** your logs and photos are stored encrypted (AES-256-GCM) with a key
  kept in the keyring (gnome-keyring). It needs no PIN, so reminders keep working. If the key is
  ever missing, nothing is deleted: RideCtrl says it can't open your logs, offers to try again,
  and only starts empty (keeping the old file aside) when you ask.
- **App lock** with its own PIN (at least 6 digits, obvious ones refused, stretched with 600,000 rounds
  of PBKDF2, never stored), optional fingerprint unlock through fprintd (the PIN is still needed after a
  restart and at least every 72 hours), a wait after 5 wrong PINs that doubles up to 15 minutes and
  survives restarts, "Lock again" as soon as you leave or after 1, 5, 15 or 60 minutes or only at
  restart, and "Forgot PIN?" (asked twice, then the phone's own password; it erases everything RideCtrl
  keeps and turns the lock off).
- **Ctrl Tonal look**, as in RideCtrl for Android: every screen built from deep tones of one colour
  family (soft light ones in light mode), cards and settings lists as solid rounded blocks one tone
  above the background with icons in small tiles, the Pulse ring on the Garage (filling up, with a soft
  glow), and the floating pill tab bar (see-through in the bar tone over a blur of what scrolls under
  it; the selected tab on a soft accent pill with its name). Dark and light follow Phosh's dark-style
  setting or your choice (System, Light, Dark, Black). **Colour from wallpaper** (on by default) takes
  the tones from the phone's accent colour, otherwise from RideCtrl's indigo; **Reduce transparency**
  makes the tab bar solid and blurs nothing. System fonts only (the phone's monospace font for numbers
  and labels). A tablet layout, and English, Dutch, French and German following the phone's language.
- **Short vibrations** when you switch tabs, flip a switch or type your PIN; a firmer one after a wrong
  PIN. They follow the phone's own feedback setting (feedbackd): on silent nothing vibrates. The app has
  no switch of its own for them.
- **Hidden easter eggs**: vehicles past 10,000 km get a "10,000 km club" badge under the odometer,
  two-strokes a "Two-stroke hero" one.

Photos come from the file chooser (**Gallery**) or the phone's camera inside RideCtrl
(**Camera**); they're turned upright, downscaled to at most 2560 px and stored as JPEG.
They can be JPEG, PNG, TIFF or WebP pictures.

Reminders and automatic backups run in RideCtrl's own background process: while reminders or
automatic backups are on, RideCtrl keeps running after you close its window and starts with your
phone (without a window). The reminder check runs once a day from 09:00 and a few seconds after
every change to your logs; the automatic backup runs when it's due, from 03:00.

With [NtfyCtrl](https://github.com/VoidedKN0X/NtfyCtrl-Linux) installed and switched on, RideCtrl
doesn't stay running for this: NtfyCtrl's one small service wakes it at 09:00 and 03:00 (without a
window), it checks, notifies or writes the backup, and ends again. Without NtfyCtrl everything
works as described above.

## Install on your phone (postmarketOS / Alpine, aarch64)

**With apk (recommended).** Add the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk) to the phone once (three commands, in its README), then:

```sh
sudo apk add ridectrl
```

It installs in `/usr` with everything it needs, and updates with the rest of the system (`sudo apk upgrade`, or GNOME Software's updates).

**Or by hand, from a release:**

Download `RideCtrl-Linux-<version>-aarch64-alpine.tar.gz` from the
[latest release](https://github.com/VoidedKN0X/RideCtrl-Linux/releases/latest), then on the phone:

```sh
sudo apk add gtk4.0 libadwaita gnome-keyring gstreamer gst-plugins-base
tar xzf RideCtrl-Linux-*-aarch64-alpine.tar.gz && cd RideCtrl-Linux-*-aarch64-alpine
sh install.sh
```

(GStreamer and its base plugins are only used by **Camera** next to the photos; postmarketOS
with Phosh already has them, with the camera through PipeWire/libcamera.)

On the **Garage** tab, tap **+** and add your vehicle. For a 2-stroke keep **Start with the
scooter service list** on (for a 4-stroke, **Start with the 4-stroke scooter service list**), then
fill in your own intervals under **Maintenance**. Log fills with **Fuel** on the dashboard; fill up
to the top and mark **Filled up**: consumption shows from the second full fill.

## Built by GitHub

**Built by GitHub, not on a personal computer.** Releases are built by [GitHub Actions](.github/workflows/ci.yml)
from the code in this repository, natively on aarch64 in Alpine edge, after the tests pass; the job that
builds has no secrets and the job that publishes runs none of the app's code.

**Check a download.** Compare `sha256sum RideCtrl-Linux-<version>-aarch64-alpine.tar.gz` with the SHA-256 in
the release notes, and check where it was built with the [GitHub CLI](https://cli.github.com/):
`gh attestation verify RideCtrl-Linux-<version>-aarch64-alpine.tar.gz -R VoidedKN0X/RideCtrl-Linux --signer-workflow VoidedKN0X/ctrl-apk/.github/workflows/app-release.yml`
(the release workflow is shared by all Ctrl apps and lives in the Ctrl apk repository).

## Privacy

RideCtrl never goes online: it has no network code, no server of its own and no analytics. The links on the You page open in your browser, only when you tap them.

## Security

Found a security problem? Please don't open a public issue: [report it privately](https://github.com/VoidedKN0X/RideCtrl-Linux/security/advisories/new). [SECURITY.md](SECURITY.md) says what counts, which versions get fixes and how releases are built and protected.

## Development

Building from source and testing: [DEVELOPMENT.md](DEVELOPMENT.md).

## Support the project

RideCtrl is free and open source. If it's useful to you, you can support development on [GitHub Sponsors](https://github.com/sponsors/VoidedKN0X). Bugs and ideas are welcome in the [issue tracker](https://github.com/VoidedKN0X/RideCtrl-Linux/issues). Starring the repo helps too.

## The Ctrl series

Native apps for self-hosted services and everyday tools, all with the same design. Most of them exist for Android and for Linux phones (postmarketOS / Phosh). The Android apps install from their Releases page or the [CtrlF-Droid](https://github.com/VoidedKN0X/CtrlF-Droid) F-Droid repo, the Linux apps with apk from the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk).

| App | What it's for | Android | Linux |
| --- | --- | --- | --- |
| AdCtrl | Control your AdGuard Home DNS server | [AdCtrl](https://github.com/VoidedKN0X/AdCtrl) | [AdCtrl-Linux](https://github.com/VoidedKN0X/AdCtrl-Linux) |
| ArrCtrl | Radarr, Sonarr, Prowlarr, Bazarr, qBittorrent, autobrr and Cleanuparr in one app | [ArrCtrl](https://github.com/VoidedKN0X/ArrCtrl) | [ArrCtrl-Linux](https://github.com/VoidedKN0X/ArrCtrl-Linux) |
| AskCtrl | Chat with Claude, OpenAI and your own AI servers, with your own keys | [AskCtrl](https://github.com/VoidedKN0X/AskCtrl) | [AskCtrl-Linux](https://github.com/VoidedKN0X/AskCtrl-Linux) |
| AuthCtrl | Offline two-factor authenticator with an encrypted vault | [AuthCtrl](https://github.com/VoidedKN0X/AuthCtrl) | [AuthCtrl-Linux](https://github.com/VoidedKN0X/AuthCtrl-Linux) |
| BeamCtrl | TV remote for phones with an IR blaster | [BeamCtrl](https://github.com/VoidedKN0X/BeamCtrl) | – |
| BinCtrl | Waste collection calendar for Belgium, with reminders | [BinCtrl](https://github.com/VoidedKN0X/BinCtrl) | [BinCtrl-Linux](https://github.com/VoidedKN0X/BinCtrl-Linux) |
| CallCtrl | Phone app: dialer, call history and in-call screen | [CallCtrl](https://github.com/VoidedKN0X/CallCtrl) | – |
| CameraCtrl | Private camera with RAW (DNG) on every lens | [CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl) | [CameraCtrl-Linux](https://github.com/VoidedKN0X/CameraCtrl-Linux) |
| ChatCtrl | Matrix chat client for matrix.org and self-hosted Synapse | [ChatCtrl](https://github.com/VoidedKN0X/ChatCtrl) | [ChatCtrl-Linux](https://github.com/VoidedKN0X/ChatCtrl-Linux) |
| ClockCtrl | Alarms, timers, stopwatch and world clock | [ClockCtrl](https://github.com/VoidedKN0X/ClockCtrl) | [ClockCtrl-Linux](https://github.com/VoidedKN0X/ClockCtrl-Linux) |
| ContactCtrl | Contacts: browse, edit, import and export | [ContactCtrl](https://github.com/VoidedKN0X/ContactCtrl) | – |
| CordCtrl | Unofficial, native Discord client | [CordCtrl](https://github.com/VoidedKN0X/CordCtrl) | [CordCtrl-Linux](https://github.com/VoidedKN0X/CordCtrl-Linux) |
| CraftyCtrl | Manage Minecraft servers on Crafty Controller | [CraftyCtrl](https://github.com/VoidedKN0X/CraftyCtrl) | [CraftyCtrl-Linux](https://github.com/VoidedKN0X/CraftyCtrl-Linux) |
| DateCtrl | Calendar for the calendars on your phone and your accounts | [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) | [DateCtrl-Linux](https://github.com/VoidedKN0X/DateCtrl-Linux) |
| DiagCtrl | Offline phone tests and reports | [DiagCtrl](https://github.com/VoidedKN0X/DiagCtrl) | – |
| DocCtrl | Private, offline viewer for PDFs, e-books and comics | [DocCtrl](https://github.com/VoidedKN0X/DocCtrl) | [DocCtrl-Linux](https://github.com/VoidedKN0X/DocCtrl-Linux) |
| FilesCtrl | File manager with NFS, SMB, SFTP, FTP and WebDAV | [FilesCtrl](https://github.com/VoidedKN0X/FilesCtrl) | [FilesCtrl-Linux](https://github.com/VoidedKN0X/FilesCtrl-Linux) |
| FluxCtrl | Native Fluxer chat client with voice and video calls | [FluxCtrl](https://github.com/VoidedKN0X/FluxCtrl) | [FluxCtrl-Linux](https://github.com/VoidedKN0X/FluxCtrl-Linux) |
| FrigateCtrl | Watch and review your Frigate NVR cameras | [FrigateCtrl](https://github.com/VoidedKN0X/FrigateCtrl) | [FrigateCtrl-Linux](https://github.com/VoidedKN0X/FrigateCtrl-Linux) |
| GalleryCtrl | Private, offline gallery with an encrypted vault | [GalleryCtrl](https://github.com/VoidedKN0X/GalleryCtrl) | [GalleryCtrl-Linux](https://github.com/VoidedKN0X/GalleryCtrl-Linux) |
| HomeCtrl | Native app for your Home Assistant | [HomeCtrl](https://github.com/VoidedKN0X/HomeCtrl) | [HomeCtrl-Linux](https://github.com/VoidedKN0X/HomeCtrl-Linux) |
| ImmichCtrl | Photos and backup for your Immich server | [ImmichCtrl](https://github.com/VoidedKN0X/ImmichCtrl) | [ImmichCtrl-Linux](https://github.com/VoidedKN0X/ImmichCtrl-Linux) |
| JellyCtrl | Movies, shows, music and Live TV from Jellyfin | [JellyCtrl](https://github.com/VoidedKN0X/JellyCtrl) | [JellyCtrl-Linux](https://github.com/VoidedKN0X/JellyCtrl-Linux) |
| LijnCtrl | Live De Lijn bus and tram departures | [LijnCtrl](https://github.com/VoidedKN0X/LijnCtrl) | [LijnCtrl-Linux](https://github.com/VoidedKN0X/LijnCtrl-Linux) |
| LinkCtrl | Connect your phone and computer (KDE Connect) | [LinkCtrl](https://github.com/VoidedKN0X/LinkCtrl) | [LinkCtrl-Linux](https://github.com/VoidedKN0X/LinkCtrl-Linux) |
| LumenCtrl | Private, offline photo and video editor | [LumenCtrl](https://github.com/VoidedKN0X/LumenCtrl) | [LumenCtrl-Linux](https://github.com/VoidedKN0X/LumenCtrl-Linux) |
| MailCtrl | Email for Gmail and Proton Mail | [MailCtrl](https://github.com/VoidedKN0X/MailCtrl) | [MailCtrl-Linux](https://github.com/VoidedKN0X/MailCtrl-Linux) |
| MapsCtrl | Private, offline maps and navigation | [MapsCtrl](https://github.com/VoidedKN0X/MapsCtrl) | [MapsCtrl-Linux](https://github.com/VoidedKN0X/MapsCtrl-Linux) |
| MemoCtrl | Notes on your Memos server | [MemoCtrl](https://github.com/VoidedKN0X/MemoCtrl) | [MemoCtrl-Linux](https://github.com/VoidedKN0X/MemoCtrl-Linux) |
| NaviCtrl | Music player for Navidrome servers | [NaviCtrl](https://github.com/VoidedKN0X/NaviCtrl) | [NaviCtrl-Linux](https://github.com/VoidedKN0X/NaviCtrl-Linux) |
| NtfyCtrl | Shared ntfy push service for the Ctrl apps, with topics and history | – | [NtfyCtrl-Linux](https://github.com/VoidedKN0X/NtfyCtrl-Linux) |
| PaperCtrl | Scan and browse documents on Paperless-ngx | [PaperCtrl](https://github.com/VoidedKN0X/PaperCtrl) | [PaperCtrl-Linux](https://github.com/VoidedKN0X/PaperCtrl-Linux) |
| PrintCtrl | Bambu Lab printers through Bambuddy, and Spoolman spools | [PrintCtrl](https://github.com/VoidedKN0X/PrintCtrl) | [PrintCtrl-Linux](https://github.com/VoidedKN0X/PrintCtrl-Linux) |
| ProxCtrl | Manage your Proxmox VE server | [ProxCtrl](https://github.com/VoidedKN0X/ProxCtrl) | [ProxCtrl-Linux](https://github.com/VoidedKN0X/ProxCtrl-Linux) |
| RecorderCtrl | Private, offline voice recorder | [RecorderCtrl](https://github.com/VoidedKN0X/RecorderCtrl) | [RecorderCtrl-Linux](https://github.com/VoidedKN0X/RecorderCtrl-Linux) |
| ReelCtrl | Video and music player for the files on your phone and network streams | [ReelCtrl](https://github.com/VoidedKN0X/ReelCtrl) | [ReelCtrl-Linux](https://github.com/VoidedKN0X/ReelCtrl-Linux) |
| **RideCtrl** (this app) | Offline maintenance, fuel and mod log for your vehicles | [RideCtrl](https://github.com/VoidedKN0X/RideCtrl) | [RideCtrl-Linux](https://github.com/VoidedKN0X/RideCtrl-Linux) |
| SeerrCtrl | Request movies and shows on Seerr / Jellyseerr | [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl) | [SeerrCtrl-Linux](https://github.com/VoidedKN0X/SeerrCtrl-Linux) |
| SendCtrl | Send files and text to nearby devices with LocalSend | [SendCtrl](https://github.com/VoidedKN0X/SendCtrl) | [SendCtrl-Linux](https://github.com/VoidedKN0X/SendCtrl-Linux) |
| ShutterCtrl | Remote control and photo transfer for Canon cameras | [ShutterCtrl](https://github.com/VoidedKN0X/ShutterCtrl) | – |
| SkyCtrl | Weather, air quality, pollen and warnings for your places | [SkyCtrl](https://github.com/VoidedKN0X/SkyCtrl) | [SkyCtrl-Linux](https://github.com/VoidedKN0X/SkyCtrl-Linux) |
| SoundCtrl | JBL headphones and speakers, without the account | [SoundCtrl](https://github.com/VoidedKN0X/SoundCtrl) | – |
| SumCtrl | Offline calculator, unit converter and work tools | [SumCtrl](https://github.com/VoidedKN0X/SumCtrl) | [SumCtrl-Linux](https://github.com/VoidedKN0X/SumCtrl-Linux) |
| SynapseCtrl | Administer your Matrix Synapse server | [SynapseCtrl](https://github.com/VoidedKN0X/SynapseCtrl) | [SynapseCtrl-Linux](https://github.com/VoidedKN0X/SynapseCtrl-Linux) |
| TalkCtrl | Cardo intercom settings, radio and updates | [TalkCtrl](https://github.com/VoidedKN0X/TalkCtrl) | – |
| TapoCtrl | Tapo plugs, bulbs and cameras on your home network | [TapoCtrl](https://github.com/VoidedKN0X/TapoCtrl) | [TapoCtrl-Linux](https://github.com/VoidedKN0X/TapoCtrl-Linux) |
| TextCtrl | Private SMS and MMS messaging | [TextCtrl](https://github.com/VoidedKN0X/TextCtrl) | – |
| TrueCtrl | Monitor and manage your TrueNAS server | [TrueCtrl](https://github.com/VoidedKN0X/TrueCtrl) | [TrueCtrl-Linux](https://github.com/VoidedKN0X/TrueCtrl-Linux) |
| TubeCtrl | YouTube without ads, with SponsorBlock, Return YouTube Dislike and DeArrow | [TubeCtrl](https://github.com/VoidedKN0X/TubeCtrl) | [TubeCtrl-Linux](https://github.com/VoidedKN0X/TubeCtrl-Linux) |
| VaultCtrl | Bitwarden and Vaultwarden password manager | [VaultCtrl](https://github.com/VoidedKN0X/VaultCtrl) | [VaultCtrl-Linux](https://github.com/VoidedKN0X/VaultCtrl-Linux) |
| WakeCtrl | Keep the screen awake, per app or while charging | [WakeCtrl](https://github.com/VoidedKN0X/WakeCtrl) | – |
| WrtCtrl | Manage your OpenWrt router | [WrtCtrl](https://github.com/VoidedKN0X/WrtCtrl) | [WrtCtrl-Linux](https://github.com/VoidedKN0X/WrtCtrl-Linux) |

## License

RideCtrl for Linux is free software under the GNU General Public License v3 (GPL-3.0-only). See [LICENSE](LICENSE).

## What can't exist on Phosh

**Hide in screenshots** and **Hide in recent apps**: Wayland compositors give apps no way to keep their
window out of screenshots or the app switcher, so those two switches are left out. **Exact alarms** are
an Android permission: reminders are checked once a day from 09:00 (and right after a change to your
logs), not at a time to the minute. **Battery optimisation advice** ("unrestricted battery use") is an
Android setting; on Linux RideCtrl keeps running in the background while reminders or automatic backups
are on, or lets NtfyCtrl wake it. A check that falls while the phone sleeps happens when it wakes. **The
phone's screen lock for "Forgot PIN?"**: there is no API for apps to ask for it, so RideCtrl asks for
the phone's password. **Android's share sheet** doesn't exist: exports and backups are saved through the
file chooser. **Home-screen shortcuts** are the desktop file's actions (`ridectrl --shortcut fuel`,
`premix`, `temp`). **Per-app language** is an Android setting; RideCtrl follows the phone's language.
**"Colour from wallpaper"** uses the accent colour chosen in the phone's settings.
