# RideCtrl for Linux phones

A native GTK4/libadwaita version of [RideCtrl](https://github.com/VoidedKN0X/RideCtrl), the
offline maintenance, fuel and mod log for your scooter, motorbike or car, for Linux phones
(postmarketOS/Alpine, Phosh). Written in Rust with the Android app's Ctrl Tonal look. No
Android runtime, no emulation, no web view. It never goes online.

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
- **Backup** to one file with every photo, optionally **encrypted** with a password (AES-256-GCM,
  PBKDF2-HMAC-SHA256 with 600,000 rounds); restore from it; **CSV export** for spreadsheets. The
  files are the Android app's own format, so backups move between your Android phone and your
  Linux phone in both directions.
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
- **App lock** with its own PIN (at least 6 digits, obvious ones refused, stretched with 600,000
  rounds of PBKDF2, never stored), optional fingerprint unlock through fprintd (the PIN is still
  needed after a restart and at least every 72 hours), a wait after 5 wrong PINs that doubles up to
  15 minutes and survives restarts, "Lock again" as soon as you leave or after 1, 5, 15 or 60
  minutes or only at restart, and "Forgot PIN?" (deletes everything and turns the lock off).
- **Ctrl Tonal look**, as in RideCtrl 0.14 for Android: every screen built from deep tones of one
  colour family (soft light ones in light mode), cards and settings lists as solid rounded blocks one
  tone above the background with icons in small tiles, the Pulse ring on the Garage (filling up, with
  a soft glow), and the floating pill tab bar (see-through in the bar tone over a blur of what scrolls under it; the selected tab on a soft
  accent pill with its name). Dark and light follow Phosh's dark-style setting or your choice
  (System, Light, Dark, Black). **Colour from wallpaper** (on by default) takes the tones from the
  phone's accent colour, otherwise from RideCtrl's indigo; **Reduce transparency** makes the tab bar
  solid and blurs nothing. Switches and tabs tick through feedbackd. System fonts only (the phone's monospace font for
  numbers and labels). A tablet layout, and English, Dutch, French and German following the
  phone's language.
- **Hidden easter eggs**: vehicles past 10,000 km get a "10,000 km club" badge under the odometer,
  two-strokes a "Two-stroke hero" one.

Photos come from the file chooser (**Gallery**) or the phone's camera inside RideCtrl
(**Camera**); they're turned upright, downscaled to at most 2560 px and stored as JPEG.

Reminders and automatic backups run in RideCtrl's own background process: while reminders or
automatic backups are on, RideCtrl keeps running after you close its window and starts with your
phone (without a window). The reminder check runs once a day from 09:00 and a few seconds after
every change to your logs; the automatic backup runs when it's due, from 03:00.

## Development

Building from source and testing: [DEVELOPMENT.md](DEVELOPMENT.md).
