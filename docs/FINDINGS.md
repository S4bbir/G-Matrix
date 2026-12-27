# Findings

## Sources

- **Armoury Crate installer.** Its app code is encrypted. The encryption was not broken, so that code was not analysed. The layout comes from ASUS's published screenshots.
- **G-Helper 1.0.0** (an open source .NET program), examined with REA. Firmware numbers and the order of operations come from it. No code was copied.
- **This laptop,** a ROG Strix G16 G614PH, by read-only queries.

## Firmware

Commands go to `\\.\ATKACPI` with control code `0x22240C`. `DSTS` reads and `DEVS` writes. A reading with bit 16 set means the laptop has that feature. The numbers are in `src/acpi.rs`.

- Choosing a mode reloads factory settings, so the mode is sent first, then fan curves, then power limits.
- The firmware honours CPU limits only after fan curves have been sent.
- Reading the operating mode always gives 3 here, whatever was set. It only says the laptop has modes, so GMatrix remembers the mode it set, until the laptop restarts.
- Switching to 60 Hz turned panel overdrive off, and 240 Hz did not turn it on again. GMatrix puts it back.
- Windows can hold a power mode other than the chosen one, so the chosen one is what must be saved and restored.
- The keyboard has a second lighting interface, a standard HID LampArray (usage page 0x59): 4 key zones and 4 light bar corners. While an app holds it, the keyboard ignores its own effects. G-Helper was stopped while holding it, which is why GMatrix's lighting did nothing at first. `lamps.rs` hands it back before every built-in effect.
- Lighting commands are sent as output reports after an `ASUS Tech.Inc.` greeting, as G-Helper does. The keyboard's answer to the description request matches G-Helper's log.
- Fn lock reads 3 here: bit 0 is the state. G-Helper notes that some models reverse its meaning. That is not checked here.
- The laptop accepts a charge limit but does not report it.
- Ultimate to Standard, and back, needs a restart. Eco needs Standard first.

The keyboard is USB `0B05:19B6`: lighting packets start with `0x5D`, special keys with `0x5A`.

Not present on this laptop: mini-LED, ScreenPad, XG Mobile, camera shutter, status LED, CPU core control.

## Other ASUS laptops

From G-Helper's source, not checked on real hardware. The rules are in `src/laptop.rs`, and `Fitted` in `src/acpi.rs` applies them.

- Zenbook, Vivobook, ExpertBook and ProArt use other numbers for modes (`0x110019`, with Silent and the fastest mode swapped), eco (`0x90120`) and the GPU switch (`0x90026`).
- TUF and office keyboards are lit through the firmware: color `0x100056` or `0x10005A`, level `0x50021`, states `0x100057`. New TUF models also have a USB keyboard, so both are told.
- Many special keys arrive as the Windows event `AsusAtkWmiEvent` in `ROOT\WMI`, with the same codes as over USB.
- Fn lock is reversed on TUF. Some models take only 60, 80 or 100% as charge limit.
- Laptops with only AMD parts limit the processor with `0x1200B0`. The ten-second limit is only for AMD processors.
- Models without fan curves may take a lowest and a highest fan power instead (`0x110022`, `0x110023`).
- GPUs other than NVIDIA's are read from Windows' own counters: name, load and, if the firmware tells it, temperature.
- The program contains the C runtime, because a clean PC may lack `vcruntime140.dll`.

## Overlay and updates

- Frames are counted from Windows' own event trace (graphics kernel, event 184), which only administrators may read. `gmatrix.exe --admin fps` does that after one approval per run, and shares four numbers with the app.
- Processor power comes from Windows' "Energy Meter" counter, without administrator rights.
- Updates come from the same ASUS address G-Helper uses. A driver is matched by hardware id with a device in this laptop, and its version is read from Windows.

## Icons and animation

- Icons are SVG drawings made for this app (`src/ui/icons.rs`), rendered with `resvg` at the exact screen size. They are not ASUS's files.
- Movement is in `src/ui/motion.rs` and stops when "Animation effects" is off in Windows. Usage bars move at about 30 frames a second: at the full 240 Hz the Home page used 12% of a processor core instead of 3%.
- Fan icons turn in proportion to the real speed, but slower. They and the keyboard preview move only while GMatrix is in front: 13 to 15% of one core then, 3 to 4% behind other windows.
- The Audio rings read Windows' own level meters. Nothing is recorded, and reading the microphone's meter does not turn the microphone on.
- Sound boost is Windows' Loudness Equalization, set per device through the same interface as the Sound control panel, without administrator rights. Measured on the laptop speakers: a -45 dB tone came out 15 dB louder, a -25 dB tone stayed the same. Not confirmed on Bluetooth headphones. Windows' list of active effects says "off" even where the boost works, so it is not used.
- `assets/laptops` holds our own 3D pictures of seven kinds of laptop, each with a map of where its lights fall. Make them again with `blender -b --factory-startup -P art/laptops.py -- <folder>` and `python art/pack.py <folder>`. The model name decides which one is shown.
- Game covers come from Steam's picture folder on this PC, and other games show their program's icon. Nothing is downloaded.
- The preview shows the colors being sent for effects GMatrix draws. For effects the keyboard runs itself, and any effect only pointed at, it is an imitation whose timing is estimated.

## Tested

- 110 automated tests, including simulated TUF, Zenbook, Flow and older Strix laptops: packets, icons, animation, limits, settings, game profiles, read-only mode, and the interface. The interface tests press almost every control on every page (not those that open another program) against a stand-in laptop, and check the commands sent by the main ones.
- On the laptop: all readings, every page, start in tray, open from tray, close to tray, and the real-time monitor.
- On the laptop: the Update Center against ASUS's server. It found the installed version of every driver ASUS lists for the parts of this laptop. The versions of the touchpad, USB (ASMedia) and charging (PD) firmware cannot be read.
- On the laptop: writing the current overdrive and start-up sound values back unchanged.

- On the laptop, with G-Helper closed (`cargo run --release --example live_test`): Silent, Performance and Turbo (total fan speed 7800, 9000 and 10100 RPM), Windows power mode, screen brightness, 60 and 240 Hz. The keyboard accepted the lighting commands and Windows accepted the color preset; neither can be read back.

## Not tested on real hardware

Really changing fan curves, power limits, GPU clocks, GPU mode, charge limit, Fn lock and lid action; special keys, macro recording and playback, freeing memory, stopping apps and services, starting with Windows, memory for the integrated graphics, optimal brightness, NVIDIA services, USB-C charger, clamshell mode, hibernate time, the frame counter with real approval, and moving the overlay with the mouse.
