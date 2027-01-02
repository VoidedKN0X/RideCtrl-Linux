# Changelog

What changed in each release of RideCtrl for Linux, newest first. Every release on the [Releases page](https://github.com/VoidedKN0X/RideCtrl-Linux/releases) has the same notes, with the download and its SHA-256.

This file follows the release list in the app's AppStream metadata (`data/com.vknxworks.RideCtrl.metainfo.xml`), which is what GNOME Software shows.

## v1.0.33 (2027-01-02)

**Fixed**

- With the phone on its side and the keyboard open there is only a low strip left for the app. The field you type in now stays in sight there in more cases, also with very large text
- Date and time: a number that can't be is now marked, and the app says what it can be. Before, the old number was kept without a word. An hour like 99 can no longer be saved
- A finger that goes up or down over a number field scrolls the page and leaves the number alone. A tap on the field opens the on-screen keyboard
- A file of the app that is read at the very moment it is saved for the first time no longer counts as damaged
- A newer library for the connection with the phone's keyring, where the app keeps its keys

Tested on a PC with the phone's system and made-up vehicles: fuel added and found again in the log and in the consumption, right and wrong times; 400 starts with and without a PIN. On a Fairphone 6: the update from 1.0.32 with a PIN, the vehicles kept, a wrong and the right PIN, five starts while locked. Not tried: long use.

## v1.0.32 (2026-12-31)

**Fixed: a rare crash.** RideCtrl could, rarely, close by itself while a window to save a file closed.

Checked on a PC with the phone's system and made-up vehicles: a CSV file saved, cancelled and replaced, and every page in German and French on a screen of 360 points. On the version before, whose editors and files are the same: every field of the editors (vehicle, fuel, maintenance, odometer, tyres, jetting, temperatures, mods, notes, documents) changed, saved and opened again, and a backup with a password made and restored. On a Fairphone 6: the update from 1.0.31 with a PIN, a wrong and the right PIN, five starts. Not tried: a file window on the phone itself.

## v1.0.31 (2026-12-30)

"Forgot PIN?" now erases only once your phone's keyring is open. The keyring can ask for its password first, and that question can stay up for two minutes; before, your vehicles and settings were already deleted while it waited (found by reading). Close the question, leave it unanswered or answer the phone's own question with no, and nothing is touched: the page says the lock is still on. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.30 with a PIN, a wrong PIN refused, the right one opens, five locked starts in a row, and "Forgot PIN?" to its end. On a PC with the phone's system: every file compared before and after for each of those answers, and every page in German and French on a window 360 px wide.

## v1.0.30 (2026-12-30)

With large text, the grey hint in an empty field stays whole: its letters get smaller or its text is shorter; before, its end was cut off. An empty checklist now says so on its edit page, where there was only a blank space. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.29 with a PIN, PIN changed, after a restart the old one is refused and the new one opens, and the empty checklist opened. On a PC with the phone's system: every page in German and French at twice the text size, and 100 starts with and without a PIN. Not tried: turning the phone itself, a real finger.

## v1.0.29 (2026-12-30)

With the phone on its side, the page for your PIN goes back to its top after a wrong PIN, so you see "Wrong PIN" or how long to wait. Before, that text stayed out of sight when you had scrolled down to the lower digits. When the phone asks for the keyring's password while the app is locked, you can type your PIN meanwhile: the page says that it waits and opens by itself once you've answered. While the keyring hasn't answered, your rides wait and come by themselves; "Start empty" is no longer offered then. "Try again" asks the keyring again. At normal text size the plate, the ratios in Tools and "Average" on Fuel economy stay on one line. The symbol in the first card on the You page keeps its square; it was drawn stretched. A picture with so many points that opening it could fill the phone's memory is left out. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.28 with a PIN, a wrong PIN refused, PIN changed, after a restart the old one is refused and the new one opens. On a PC with the phone's system: the lock page on its side at two text sizes with wrong PINs, the wait and the right PIN, the PIN typed while the keyring's question is up, a keyring that answers late, the pages named above, and 100 starts with and without a PIN. Not tried: turning the phone itself, a real finger.

## v1.0.28 (2026-12-30)

**Fixed: every page fits the phone in very large text and with long names.** In German, French and very large text, Tyres, Garage, Jetting and the tuning results were wider than the phone, so part of them, buttons included, was off the screen. Long vehicle, part and station names and long titles go on in the next line. In Costs, amounts that would run into each other now stand each on their own line with a lying bar.

**The app lock.** With a keyboard, Enter gives your PIN also when a digit button has the focus; before, it typed that digit. After "Forgot PIN?" and Cancel you can type at once. And "Forgot PIN?" erases nothing any more if you opened the app with your finger while your phone was still asking for its password.

**JPEG XL pictures** and drawings (SVG) are no longer opened as photos: a damaged one could keep the phone busy without end. Photos in JPEG, PNG, TIFF and WebP work as before.

Tested on a PC with the phone's system, with made-up vehicles: 26 pages and 15 forms in German and French in very large text, and with long names in normal and very large text; damaged JPEG XL files as photos of vehicles, mods and documents; the PIN page with a keyboard, upright and on its side; "Forgot PIN?" refused, agreed to, and agreed to after the app was opened by a made-up fingerprint; 100 starts locked and 100 with the lock off. On a Fairphone 6: the update from 1.0.27 with a PIN, "Forgot PIN?" refused, five starts while locked. Not tried: the phone's own password prompt, fingerprint reader and camera.

## v1.0.27 (2026-12-29)

The symbol in the first card on the You page keeps its square; it was drawn stretched.

## v1.0.26 (2026-12-29)

Long notes: when you typed past the bottom of the screen, the page stayed where it was and you no longer saw what you wrote. Now the page follows the line you type, in the notes and on the specs sheet. In a low window (the phone on its side, with the keyboard open) the tab bar and the Save button step aside, so the field you type in stays readable, and it comes back into sight when you turn the phone. Tested on a PC with the phone's system, at normal and double text size; typing a long note and the update from 1.0.25 with an app PIN, a change of the PIN and a restart were also checked on a Fairphone 6. Not tried on the phone: typing with its own keyboard while it lies on its side.

## v1.0.25 (2026-12-28)

Large text: what you couldn't read whole is now shown on more lines, tiles and fields stand below each other when there is no room beside each other, and the dates and names under the charts no longer run into each other. The PIN of the app lock is now saved more carefully: if the phone's storage is full or the keyring doesn't take it, the change is refused, RideCtrl says so and your old PIN keeps working. A rare case in which the app wouldn't have opened is gone; it was found by reading the code and never seen in RideCtrl. Found by testing on a PC; the charts, the profile page, the backup password, the premix calculator, a new fuel entry and the update with a change of the PIN were also checked on a Fairphone 6.

## v1.0.24 (2026-12-27)

**Better:** The calendar you choose a date in is now in the language of the app; before, its months and weekdays were in English and the week began on Sunday. When you turn on "Unlock with fingerprint" and leave Settings before you touch the reader, the question for your finger ends; before, it went on, and a later touch still turned it on.

Checked on a PC with the phone's system: the calendar in four languages and three text sizes, a fill-up saved under a date in another year, and the fingerprint with a stand-in reader. Checked on a Fairphone 6: the update keeps your PIN, a wrong one is refused, the app locks when another app covers it, choosing a day in another month in the calendar (in English), and the lock page in German with very large text. Not tried: a real finger, a screen reader.

## v1.0.23 (2026-12-26)

Changing the PIN: when RideCtrl locked between your current and your new PIN and was opened with a fingerprint, it went on without asking for the current one, so a new PIN could be set without it. It starts at the current PIN again now.

A screen reader now says the name of the delete key on the PIN page.

Checked on a PC with the phone's system: locked at the new PIN, opened with a stand-in fingerprint reader; the current PIN is asked, a new one is refused, the old one still opens RideCtrl. Checked on a Fairphone 6: the update keeps the PIN; a wrong PIN is refused. Not tried: a real finger.

## v1.0.22 (2026-12-26)

Turning on "Unlock with fingerprint" asks for your PIN first now, so that nobody else can add a finger as a way in. When a fingerprint is added to or removed from your phone, fingerprint unlock turns off, and the lock page says so.

After this update, RideCtrl asks for your PIN once if you unlock with a fingerprint.

The fingerprint reader is given back when you leave RideCtrl, and the question comes back by itself when you return. A reader that another app is using is tried once more, without a red message.

The page that asks for your PIN in Settings has a back button now. Leaving it while the PIN is being checked turns nothing on or off afterwards, and when the lock comes on during that check, it stays on.

A setting, a backup or a CSV file that can't be saved is said now.

Taking a photo: leaving the camera page while the photo was being stored also closed the page behind it.

In large text, messages and the buttons in questions show their whole text.

Tried on a Fairphone 6 with made-up vehicles and a stand-in fingerprint reader. The lock coming on in the middle of a PIN check and files that can't be saved were tried on a PC with the phone's system. Not tried: a real finger, and the camera page (checked by reading the code).

## v1.0.21 (2026-12-25)

a backup says so when a photo couldn't be read and isn't in it. Until now it only said "Backup saved", and restoring that backup later could have removed the photo from RideCtrl. An automatic backup without a photo now has "incomplete" in its name, never takes the place of a complete one, and the Backup page says how many photos are missing. While no complete backup can be made, the oldest incomplete one is kept too. Seen on the phone with a made-up photo; restoring wasn't tried again.

## v1.0.20 (2026-12-25)

What is saved while this phone's keyring doesn't answer is an ordinary file until the keyring answers; it is now encrypted as soon as it does, instead of at the next start. **Fixed:** the keys of the PIN page stay in place while its text changes; at large text, taps could miss. **New:** short vibrations on tabs, switches and PIN keys, and a firmer one for a wrong PIN, in the same places as on Android. They follow the phone's own feedback setting. Not tried: fingerprint, and whether the vibrations are felt.

## v1.0.19 (2026-12-25)

Logs that couldn't be read and were set aside no longer cost you their photos. In 1.0.18, photos that only such logs name were deleted at the next start; that was seen on the phone. This version keeps those photos, and older automatic backups, as long as the set-aside logs are there. New under Backup and export: delete those logs once nothing is missing. A damaged file no longer makes RideCtrl start over without a word: what can still be read stays, the damaged file is kept as a copy, and you are told once. When a change can't be saved, for example because the phone's storage is full, RideCtrl says so and saves it later. "Start empty" goes on only when the old logs are really set aside, and "Forgot PIN?" counts only when every copy is gone; these two were tested automatically, not on a phone. **Security:** when the app lock's own file is damaged or gone, RideCtrl stays locked with your PIN, or waits for the phone's keyring.

## v1.0.18 (2026-12-25)

Privacy: when you took a photo in RideCtrl and left the app with that page open, the camera stayed on, behind the app lock and while another app was in front. Nothing was saved or shown. The camera now stops as soon as the page is no longer in front of you.

## v1.0.17 (2026-12-25)

Security: while RideCtrl is locked, open menus and windows are hidden too. They come back when you unlock it, with what you typed.

## v1.0.16 (2026-12-24)

Forgot PIN? now lists what will be erased, asks twice, and asks for your phone's own password first.

## v1.0.15 (2026-12-23)

"Forgot PIN?" also deletes a log file that RideCtrl had set aside because it couldn't be read.

## v1.0.14 (2026-12-23)

The 9:00 reminders are no longer a day late when NtfyCtrl (1.0.9 or older) wakes RideCtrl just before nine.

## v1.0.13 (2026-12-23)

If "Forgot PIN?" is interrupted, RideCtrl now finishes it at the next start, before anything shows.

## v1.0.12 (2026-12-23)

"Forgot PIN?" now deletes your vehicles, logs and photos first and takes the app lock off last; if something can't be deleted, the lock stays on. The vehicle pages fit the screen with large text, prices are written the way your language does, and the yearly PDF's closing note also fits miles.

## v1.0.11 (2026-12-22)

The field for how much you filled up is called Menge in German and Quantité in French instead of a sum of money, and the costs and yearly report of an electric vehicle say Charging instead of Fuel.

## v1.0.10 (2026-12-22)

Electric vehicles have their own charging log in kWh, with kWh/100 km and the price per kWh at home and at public chargers, and backups from the Android app keep them as charges. A fuel log from another app or a spreadsheet can be brought in from a CSV file. Icons that were blank or solid are drawn properly again.

## v1.0.9 (2026-12-22)

**Changed:** With NtfyCtrl installed and switched on, RideCtrl no longer stays running for reminders and automatic backups: NtfyCtrl wakes it once a day for them. "Back up to a file" now makes the password-protected backup; the plain .zip is still there as "Back up without a password". Tapping the tab you are on scrolls back to the top; messages at the bottom wrap instead of being cut off.

## v1.0.8 (2026-12-18)

The app lock is harder to get around: the PIN is also tied to a secret in the phone's keyring, the lock stays on when its settings file is removed, the app locks when the phone's screen locks. PINs of 10 to 12 digits fit on the lock screen. Messages appear above the tab bar.

## v1.0.7 (2026-12-16)

Final review on a real phone: layout and text fixes (labels no longer cut off, in all four languages), lower idle CPU use where found, and screenshots for GNOME Software. Details in the commits.

## v1.0.6 (2026-12-15)

The floating tab bar sits lower: 12 px above the bottom edge instead of higher up, with lists, mini player, buttons and toasts moved along.

## v1.0.5 (2026-12-15)

Fixes from a security review and testing on a real phone: the app lock checks one PIN at a time (also for Enter on a keyboard), plus app-specific fixes listed in the commits.

## v1.0.4 (2026-12-15)

Full review: memory leaks fixed, lower idle battery use, smoother scrolling with the Android blur, text grows with the system text size, no keyboard popping up on page open, a "Run in the background" switch where the app can run in the background, translations and dates in your language, and many smaller look and stability fixes.

## v1.0.3 (2026-12-14)

Screens line up with the Android app: content and top bars 20 px from both edges, no doubled top bar padding.

## v1.0.2 (2026-12-14)

The Ctrl Tonal look of the Android app: colours from one tone (colour from the system accent by default), floating tab bar, Garage ring with sweep and glow, new cards and top bars, new app icon, system fonts.

## v1.0.1 (2026-12-14)

The Add service icon in Maintenance is no longer blank; the Fuel economy page no longer runs wider than the screen.

## v1.0.0 (2026-12-13)

First release.
