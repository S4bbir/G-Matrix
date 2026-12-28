# GMatrix

**A free, open source control centre for ASUS laptops.** Performance modes, fan curves, keyboard lighting, display settings and a game overlay in one small Windows program.

### [Download GMatrix](https://github.com/S4bbir/GMatrix/releases/latest) · [Website](https://s4bbir.github.io/GMatrix/)

One exe of about 9 MB. Nothing to install, no account, no ads, no usage statistics.

![The Home page with the laptop, live readings and the operating modes](docs/screenshots/home.webp)

| Fan curves and power | Keyboard lighting |
|---|---|
| ![A curve for each fan, power limits and GPU clocks](docs/screenshots/fan-curves.webp) | ![Lighting effects with a live preview of the keyboard](docs/screenshots/lighting.webp) |
| **Overlay for games** | **Display** |
| ![The overlay with its presets and options](docs/screenshots/overlay.webp) | ![Color presets for games, films and reading](docs/screenshots/display.webp) |

### Your color

![The same page in red, orange, green, blue and purple](docs/screenshots/theme-colors.webp)

Pick one of nine theme colors, or any color of your own, in **Settings > General**. The window and the game overlay follow it. The keyboard keeps its own color.

## Start

1. Close **G-Helper** and **Armoury Crate**. Two of these apps running together undo each other's settings.
2. Download `GMatrix-<version>.exe` from the [latest release](https://github.com/S4bbir/GMatrix/releases/latest) and open it.
3. GMatrix is not signed yet, so Windows may show "Windows protected your PC". If you downloaded it from this page, choose **More info > Run anyway**.

It needs Windows and ASUS's System Control Interface driver, which ASUS laptops normally have. To look around without changing anything, run it with `--read-only`.

**Does it work on your laptop?** It was built and tested on a ROG Strix G16 (G614PH). Reports from other models are very welcome, good or bad: [open an issue](https://github.com/S4bbir/GMatrix/issues/new) and add the report from **Settings > About > Compatibility report**. It has no serial number.

## About

GMatrix is written in Rust. It follows the layout of Armoury Crate and combines the laptop features of Armoury Crate and G-Helper. It is an independent app, not made or supported by ASUS, and uses its own name and icons. The laptop pictures are our own 3D models, made with `art/laptops.py` in Blender. They follow the shape of each laptop family and contain no ASUS photo, logo or wallpaper.

## What it does

| Page | Features |
|---|---|
| Home | A picture of the laptop with its live lighting; CPU, GPU, fan, memory and battery readings; Windows, Silent, Performance, Turbo and Manual modes |
| Edit Manual Mode | Several manual modes, CPU power limits, Dynamic Boost, thermal target, GPU clock offsets, CPU boost, Windows power mode, a curve for each fan |
| Overlay | Live readings on top of games: frame rate, temperatures, fans, chart, power, load, memory, battery, names and clocks; four presets, size, transparency, colors, only in games, shortcuts with Ctrl+Shift+Alt |
| System Configuration | Windows key, special keys, Fn lock, touchpad, start-up sound, lid, 60 Hz on battery, panel overdrive, power mode sync |
| Free up memory | Return unused memory, stop apps |
| GPU Performance | Ultimate, Standard, Eco, Optimized; stop apps that use the GPU |
| Lighting / Aura Sync | Static, breathing, strobing, color cycle, rainbow, starry night, music, music pulse, smart (temperature), adaptive color (screen), battery, GPU mode, gradient, four zones, off; when to light, separately for keyboard and light bar; turn off when unused, separately for charger and battery |
| Devices | ASUS mice, keyboards, headsets, mouse mats: battery, lighting effects and colors, and follow the light of the laptop. Mice also DPI stages, polling rate, lift-off, angle snapping, profiles; headsets equalizer, sidetone, noise reduction; when they turn off |
| Audio | Speaker and microphone volume and mute, live sound level, sound boost for quiet sound |
| Power | Charge limit, charge to 100% once, battery report, modes for battery and mains power |
| Key Assignment | New jobs for the ROG key, microphone key, Fn+F4, F5, C, V and E |
| Resource Monitor | Charts, recording to CSV |
| Other | Memory for the integrated graphics, optimal display brightness, PCIe power saving, network in standby, NVIDIA services, USB-C charger, clamshell mode, hibernate time, always on top |
| Scenario Profiles | Mode, refresh rate, GameVisual, lighting and Windows key for each app, undone when it closes |
| Macros | Record, edit on a timeline, play, assign to a key |
| Game Library | Finds Steam and Epic games with their covers, or add any program |
| Display Settings | Nine GameVisual presets, refresh rate, brightness |
| Feature Library | Stop and restart ASUS's background services |
| Settings | Theme color: nine ready colors or your own; start with Windows, keep running in the tray; look for new versions of GMatrix once a day and install them if you agree |
| Update Center | BIOS, firmware and drivers ASUS offers for this model, next to the installed versions. Click one to install it: GMatrix asks first, downloads it from ASUS, checks its checksum and signature, and starts ASUS's installer. Sends ASUS only the model name |

## Laptops

Built and tested on a ROG Strix G16 (G614PH). Other ROG, TUF Gaming, Zenbook, Vivobook, ExpertBook and ProArt laptops are supported from G-Helper's public source and tested only against simulated laptops. GMatrix asks the firmware what is there and hides most of what is not: a Zenbook, for example, gets modes, charge limit and backlight level, but usually no fan curves.

## Mice, keyboards and headsets

Plug one in, or its receiver, and open it on the **Devices** page. It shows only what that model has. The models are the ones in G-Helper's public source: mice (Gladius, Keris, Harpe, Chakram, Strix Impact, Pugio, Spatha, TUF M3, M4, M5, ProArt and more), keyboards (Azoth, Falchion, Strix Flare, Strix Scope, Claymore II, TUF K1, K3) and the Delta, Pelta, Cetra, Clavis and Strix Go headsets.

**None of them has been tried with GMatrix on a real device yet**, only on simulated ones. Please [tell what works and what does not](https://github.com/S4bbir/GMatrix/issues). Changing what buttons do and a color for each key are not possible yet.

If something does not work, open **Settings > About > Compatibility report** on that laptop (or run `gmatrix-cli report`) and save the file. It has no serial number.

## What is left out

- **Ryzen undervolting:** needs an extra kernel driver.
- **AI noise cancelling, Aura Wallpaper, AI Aura:** part of ASUS's own software.
- **ASUS content, promotions and user account:** ASUS's online services.
- **GPU power (TGP) limit:** this laptop has a setting, but its safe range is unknown.
- **AniMe Matrix, Slash, XG Mobile, Ally, ScreenPad and mini-LED:** not present on the laptop this was built on, so they could not be made or tested.

GameVisual presets are GMatrix's own color filters, not ASUS's color profiles.

## Safety

- Fan curves never go below ASUS's own Silent curve from 70°C up.
- CPU power limits stay within 30-90 W sustained and 30-125 W boosted. The laptop does not report its real limits, so these are cautious choices.
- Thin models get lower power limits than that.
- Eco is refused while the screen runs on the dedicated GPU.
- `gmatrix.exe --read-only` shows everything and changes nothing.
- GMatrix asks for administrator rights only for GPU clock offsets, ASUS and NVIDIA services, and counting a game's frames, one task at a time.

## Remove it

GMatrix is a single file and installs nothing. Turn off **Start with Windows** in its settings, start any ASUS services you stopped on the Feature Library page, close GMatrix from the tray, then delete the exe and the folder `%APPDATA%\GMatrix`.

## Command line

`gmatrix-cli status`, `report`, `json`, `mode NAME`, `charge PERCENT`, `selftest`.

## Build

```powershell
cargo test
cargo build --release
```

Settings are kept in `%APPDATA%\GMatrix\config.json`. See [docs/FINDINGS.md](docs/FINDINGS.md) for how the laptop is controlled and what has been tested.

Every upload is also tested and built on GitHub by [build.yml](.github/workflows/build.yml).

## Support GMatrix

GMatrix is free. If it helps you, you can [support it on SupportKori](https://www.supportkori.com/s4bbir) with a card, bKash or Nagad.

## Code signing policy

Releases are not signed yet, so Windows shows "Windows protected your PC" when you first open one. The project is preparing to apply to SignPath Foundation. If it is accepted, this will apply to signed releases:

> Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- Committers and reviewers: [S4bbir](https://github.com/S4bbir)
- Approvers: [S4bbir](https://github.com/S4bbir)
- Privacy policy: [PRIVACY.md](PRIVACY.md)

Only exe files built by GitHub from this repository will be signed, and each release is approved by hand.

## Licence

GMatrix is free software under the [GNU General Public License, version 3](LICENSE). It comes without any warranty.

The rules for different ASUS models, and how mice, keyboards and headsets are controlled, follow [G-Helper](https://github.com/seerge/g-helper) by seerge, which has the same licence. ASUS, ROG, TUF Gaming, ProArt, Zenbook, Vivobook and Armoury Crate are names of ASUSTeK Computer Inc., used here only to say which laptops GMatrix works with.
