<div align="center">

<img src="src-tauri/app-icon.svg" alt="Prism logo: a triangle outlined with a rainbow" width="112">

# Prism

**All the RGB of your PC, in one app.**

Synchronized colors on your motherboard, memory, graphics card, cooler, keyboard and more.<br>
Free, open source, and tiny once its window is closed.

[![Latest release](https://img.shields.io/github/v/release/RubanTome/Prism?label=release&color=3d9bff)](https://github.com/RubanTome/Prism/releases/latest)
[![CI](https://github.com/RubanTome/Prism/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/RubanTome/Prism/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-9a5cff)](LICENSE)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-3ddc84)](#install)

[**Download**](https://github.com/RubanTome/Prism/releases/latest) ·
[Supported hardware](#supported-hardware) ·
[Home Assistant](#home-assistant) ·
[FAQ](#faq-and-troubleshooting) ·
[Contribute](#contributing)

<img src="docs/images/lights.webp" alt="Prism showing a gaming PC, a monitor, a keyboard and a mouse mat in 3D, all lit with the same rainbow, next to the list of effects" width="100%">

</div>

> [!NOTE]
> **Prism is young, and drives a short list of devices.** [Check yours](#supported-hardware) before you install. If it is
> missing, you can still try the app with demo devices, and [ask for your hardware](#your-device-is-not-listed).

## Features

- **Everything in sync.** One effect runs across all your devices, and fast ones wait for slow ones so that they change
  together.
- **12 effects.** Solid, Breathing, Wave, Spectrum, Comet, Starry night, Strobe, Cycle and Fire, plus three that follow
  the sound your PC plays: Beat, Equalizer and Volume.
- **Your colors.** A single color, the rainbow, or a palette of up to 8 colors. Save what you like as your own modes.
- **Each device its own way.** Let one device do something else, leave it dark, or bring everything back in sync in one
  click.
- **Your setup in 3D.** Turn it, zoom on a part, click it to change it. The colors are the ones sent to your devices.
- **Small LCD screens.** Live readings or your own picture on [two AORUS devices](#lcd-screens).
- **Home Assistant.** Your lights in your home automations, with a [3D dashboard card](#dashboard-card).
- **Out of the way.** Close the window and Prism stays in the tray. It can start with Windows, straight there.
- **Signed updates**, installed only when you agree.
- **English and French**, following the language of Windows.

## A look around

The screenshots show the real interface with simulated devices.

### Effects

<img src="docs/images/effects.webp" alt="Animation: the 3D setup goes from Spectrum to Wave, Comet, Fire and Starry night" width="100%">

### One device at a time

Select a device to give it its own effect. Its settings hold what only you can know: how many LEDs are plugged into an
ARGB header, the color order of a strip that shows the wrong colors, a color balance for LEDs with another tint, or a
delay for a device that is ahead.

<img src="docs/images/device.webp" alt="The liquid cooler is selected and shines orange while every other device stays blue" width="100%">

### LCD screens

<table>
<tr>
<td width="50%"><img src="docs/images/screen-gpu.webp" alt="Settings of the graphics card screen: a sunset picture with the temperature written over it"></td>
<td width="50%"><img src="docs/images/screen-cooler.webp" alt="Settings of the round screen of the cooler, showing a temperature of 52 degrees"></td>
</tr>
<tr>
<td><b>Graphics card.</b> Readings, a picture with a reading over it, the mascot of the card, or several in turn.</td>
<td><b>Liquid cooler.</b> Four styles of readings in the color you want, or a picture with your own text.</td>
</tr>
</table>

This works with the AORUS RTX 3070 Ti MASTER and the AORUS Liquid Cooler listed below.

- The built-in readings are confirmed on both devices. **Your own pictures are not confirmed yet.** Pictures are still:
  only the first image of an animation is used.
- On the graphics card, pictures need a screen with firmware 2.3.
- Sending a picture takes up to a minute. It is stored in the memory of the screen, which wears out a little each time,
  so Prism only writes it when you send one.
- The processor temperature on the cooler needs a Ryzen processor, [PawnIO](#pawnio-and-administrator-rights) and
  administrator rights. The fans of the cooler follow the temperature Prism sends, so keep Prism in the tray.

## Install

You need a 64-bit PC with **Windows 10 or 11**.

1. **Close other lighting software**, such as SignalRGB, OpenRGB, iCUE, Armoury Crate, RGB Fusion or SteelSeries GG. Two
   programs driving the same lights undo each other.
2. Open the [latest release](https://github.com/RubanTome/Prism/releases/latest) and, under **Assets**, download the file
   that ends with `_x64-setup.exe`.
3. Run it. Windows may say that it **protected your PC**, because the installer has no paid Windows certificate. If you
   downloaded it from the link above, choose **More info**, then **Run anyway**.
4. Accept the administrator question: Prism installs in Program Files.
5. If you have [supported Corsair memory](#supported-hardware), the installer asks whether to enable its lights. This
   installs a driver: read [PawnIO and administrator rights](#pawnio-and-administrator-rights) first. You can say no and
   change your mind later in **Hardware**.
6. Open Prism, pick an effect, and enjoy.

Closing the window keeps the lights running. Prism is then next to the clock, sometimes behind the **^** arrow: click it
to open the window, or right-click it to turn the lights off or quit. To start it with your PC, turn on
**Settings > Start with Windows**.

**To uninstall**, use the Windows list of installed apps. PawnIO stays, because other programs may use it. It has its own
entry in that list.

### Updates

Prism looks for a new version on GitHub when it starts, then every 6 hours. Nothing is downloaded until you select
**Update**. Prism checks the signature of the download, installs it, then opens again.

<img src="docs/images/settings.webp" alt="Settings: start with Windows, updates, and the connection to Home Assistant" width="100%">

## Supported hardware

Prism only opens devices whose exact ids it knows.

- ✅ **Confirmed**: seen working on a real device.
- 🧪 **Should work**: the driver covers these models, but nobody has reported a test yet. [Tell us](https://github.com/RubanTome/Prism/issues/new?template=hardware.yml)
  how it goes.

| Device | Ids | What you control | Confirmed | Should work |
|---|---|---|---|---|
| **ASUS Aura** USB motherboards | `0B05:18F3` `1939` `19AF` `1AA6` `1BED` | Onboard lights, 12 V RGB headers, each LED of the ARGB headers (up to 120 per header) | ✅ `18F3` (ROG STRIX X570-F GAMING) | 🧪 The four other ids |
| **Corsair Vengeance RGB Pro** and **Pro SL** memory, DDR4, on **AMD** chipsets | Part numbers in `CMW…GX4M…` and `CMH…GX4M…` | 10 LEDs per stick | ✅ Vengeance RGB Pro (`CMW32GX4M2Z3200C16`) [¹](#memory-note) | 🧪 Other kits, Pro SL |
| **Gigabyte AORUS RTX 3070 Ti MASTER** | `10DE:2482`, subsystem `1458:408E` | 5 zones, [LCD screen](#lcd-screens) | ✅ | |
| **Gigabyte AORUS Liquid Cooler** 240, 280, 360 | `1044:7A46` | One color for the whole cooler, [LCD screen](#lcd-screens) | ✅ | 🧪 The three sizes share this id |
| **Ducky** One 2 RGB, One 2 RGB TKL, Shine 7 | `04D9:0348` `0356` | Each key | ✅ One 2 RGB TKL (`0356`) | 🧪 One 2 RGB, Shine 7 (`0348`) |
| **SteelSeries QcK Prism** cloth mouse mats | `1038:150A` `150D` `1514` `1516` `1518` `151A` `151C` `151E` `1520` | 2 zones | ✅ QcK Prism XL (`150D`) | 🧪 The eight other ids |
| **Alienware AW2521HF** and **AW2521HFL** monitors | `187C:1006` `1007` | 1 zone, at the back | ✅ AW2521HF (`1006`) | 🧪 AW2521HFL |

Fans, strips and cases have no driver of their own: plugged into a header of a supported ASUS motherboard, they light up
with it.

<a name="memory-note"></a>¹ On one PC, the memory did not answer right after Windows started. Since version 0.12.1, Prism
looks for it again during five minutes. This fix is not confirmed yet.

**Planned:** Logitech mice.

**Recognized, not supported:** the Hardware page names these devices, but Prism does not control them. ASUS Aura
addressable controllers, Gigabyte AORUS Waterforce coolers, other Alienware monitors, Corsair Dominator Platinum RGB, and
other Vengeance RGB memory.

### Your device is not listed

**Prism runs anyway.** When it finds no supported device, it shows demo devices: a simulated PC with its lights and
screens. You can try everything, nothing real changes color, and a line under the 3D view reminds you of it.

**Ask for your device** in two minutes:

1. Open **Hardware** and select **Copy report**.
2. [Open a hardware request](https://github.com/RubanTome/Prism/issues/new?template=hardware.yml) and paste it.

The report lists the ids of your motherboard, graphics card, memory and USB devices, what each driver found, and the
lighting programs that are running. It holds no serial numbers. Issues are public, so read it before you send it.

<img src="docs/images/hardware.webp" alt="The Hardware page: programs to close, motherboard, memory to enable, and USB devices with their ids" width="100%">

A request is not a promise. A driver needs a known protocol and someone with the device to test it, because a wrong
command can damage some hardware.

## Home Assistant

Prism announces itself through [MQTT discovery](https://www.home-assistant.io/integrations/mqtt/#mqtt-discovery), so
there is nothing to install in Home Assistant besides its MQTT integration.

> [!NOTE]
> Tested with a local MQTT broker, not confirmed on a full Home Assistant installation yet. Your feedback is welcome.

1. Set up an MQTT broker. With Home Assistant OS, install the Mosquitto broker app (formerly add-on). With Home
   Assistant in Docker, run [Mosquitto](https://hub.docker.com/_/eclipse-mosquitto) in a container next to it.
2. Create a login for Prism in the broker, and add the MQTT integration under **Settings > Devices & services**.
3. In Prism, open **Settings**, then enter the address of the broker, its port (usually 1883) and that login.

You get:

- One light for everything and one per device, with colors, brightness, effects and your saved modes.
- The effect speed, and a button that syncs all devices.
- For each small screen, a list that chooses what it shows, its temperature, and the picture it holds. Readings arrive
  every 30 seconds at most, because Home Assistant writes every value to its disk.

The lights show as unavailable while the PC is off.

### Dashboard card

<img src="docs/images/card.webp" alt="The Prism card: the PC and the desk in 3D, with effects, colors, brightness and speed" width="100%">

The card shows your setup in 3D and changes one device or all of them, small screens included. Home Assistant does not
know the color of each LED, so the card plays the effects by itself. Pictures are still chosen in Prism, on the PC.

1. Take `prism-card.js` from the [latest release](https://github.com/RubanTome/Prism/releases/latest).
2. Copy it to the `www` folder next to `configuration.yaml`. If you had to create this folder, restart Home Assistant.
3. Under **Settings > Dashboards**, open the menu, then **Resources**, and add `/local/prism-card.js` as a JavaScript
   module.
4. Reload the page, edit a dashboard, and add the Prism card. In YAML: `type: custom:prism-card`.

To update it, replace the file, then change the address of the resource to `/local/prism-card.js?v=2` (then 3, and so
on) so that browsers load the new one. The cards on your dashboards stay as they are.

## Privacy and security

- **No account, no telemetry.** Prism contacts GitHub to look for updates, and your MQTT broker if you connect one.
  Nothing else.
- **Your sound stays on your PC.** Music effects turn it into a few levels in memory. It is never stored or sent.
- **Updates are signed.** Prism refuses an update that does not match its key.
- **MQTT has no TLS.** Keep the broker on your home network, and use the remote access of Home Assistant from outside.
  Windows encrypts the saved password.
- **Your lights are not rewritten for good.** Prism never saves lighting to the permanent memory of a device: after a
  restart, it goes back to its own. Only the pictures you send to a screen are stored in it.
- **Fans and pumps are left alone**, with one exception: the AORUS cooler follows the processor temperature that Prism
  sends to its screen.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

### PawnIO and administrator rights

Prism itself runs without administrator rights. Two features need more, because Windows gives normal programs no access
to that hardware: the **lights of Corsair memory**, and the **processor temperature** on the AORUS cooler.

They use [PawnIO](https://pawnio.eu), a signed open source driver. Before you agree, know that:

- it gives programs with administrator rights full access to the PC;
- the FACEIT anti-cheat has been reported to block it;
- Prism then runs with administrator rights. Windows asks once, and a scheduled task starts Prism that way afterwards.

Prism only offers to install it when it finds supported memory, and never without your agreement. On the memory bus, it
only writes to lighting controllers, never to the settings of the memory itself. With an AORUS cooler and other memory,
you have to install PawnIO and run Prism as administrator yourself to get the temperature.

## FAQ and troubleshooting

<details>
<summary><b>Prism says "Demo devices. No supported hardware was found".</b></summary>

Check the [supported hardware](#supported-hardware) first. If your device is there, open **Hardware**, close the programs
listed at the top, then select **Scan again**. Still nothing?
[Open an issue](https://github.com/RubanTome/Prism/issues/new?template=bug.yml) with the report.
</details>

<details>
<summary><b>The colors flicker, or come back to something else.</b></summary>

Another program is driving the same lights. The Hardware page names the ones it knows. Some leave a service running after
you close them: uninstall them, or stop them from starting with Windows.
</details>

<details>
<summary><b>Some fans or strips stay dark, or effects stop halfway.</b></summary>

Select the ARGB header, open **Device settings**, and set the number of LEDs plugged into it: lower it until the last LED
just stays lit.
</details>

<details>
<summary><b>Red shows as green on one device.</b></summary>

Its LEDs use another color order. Select the device, open **Device settings**, pick a red, then try each color order until
it matches.
</details>

<details>
<summary><b>The same color looks slightly different on one device.</b></summary>

Prism sends the same values everywhere, but LEDs do not all have the same tint or brightness. Pick white for everything,
select the device that differs, open **Device settings**, and lower the channel that stands out in **Color balance**.
</details>

<details>
<summary><b>One device is ahead of the others.</b></summary>

Choose Strobe for everything, then raise the delay in the settings of that device until they flash together.
</details>

<details>
<summary><b>My Corsair memory stays dark.</b></summary>

Prism supports DDR4 Vengeance RGB Pro and Pro SL on AMD chipsets. Open **Hardware**: if the memory is marked **To be
enabled**, select **Enable the memory lights**. If it is dark after starting Windows, wait a few minutes, then select **Scan
again**. If that does not help, open an issue with the report.
</details>

<details>
<summary><b>The music effects do nothing.</b></summary>

They follow the sound that Windows plays, not the microphone. Play something, and check that Windows itself is not muted.
</details>

<details>
<summary><b>How much memory and processor does it use?</b></summary>

On the development laptop, with the window closed: about 1.4 MB of private memory and less than 1 % of one processor core.
The open window is a web page drawn in 3D, and takes about 450 MB. A solid color uses no processor time.
</details>

<details>
<summary><b>Does it work on Linux or macOS?</b></summary>

No. Prism relies on Windows to reach the hardware. [OpenRGB](https://openrgb.org) runs on Linux.
</details>

<details>
<summary><b>Where are my settings?</b></summary>

In `%APPDATA%\io.github.rubantome.prism`.
</details>

## Build from source

You need Windows 10 or 11, [Rust](https://rustup.rs) with the MSVC build tools, and Node.js 22 or later.

```sh
npm install
npm run tauri dev      # run the app
npm run tauri build    # build the installer
```

| Command | What it does |
|---|---|
| `npm run dev` | Opens the interface alone in a browser, with a simulated backend |
| `npm run dev:card` | Shows the card with a pretend Home Assistant, at `http://localhost:1421/card.html` |
| `npm run build:card` | Builds `dist-card/prism-card.js` |

### How it is made

| Folder | Role |
|---|---|
| [`crates/prism-core`](crates/prism-core) | The lighting engine in Rust, without any interface: effects, devices, screens |
| [`crates/prism-core/src/drivers`](crates/prism-core/src/drivers) | One file per family of hardware, tested byte by byte with fake devices |
| [`src-tauri`](src-tauri) | The Windows app, with [Tauri 2](https://tauri.app): tray, settings, updates, Home Assistant |
| [`src`](src) | The interface, in Svelte 5 and TypeScript, with its 3D in plain WebGL |
| [`src/card`](src/card) | The Home Assistant card, which shares the interface of the app |
| [`models`](models) | The Blender script that builds the 3D objects and bakes their light |

The window only shows what the engine sends. Closing it frees its memory, and the engine goes on in the tray.

## Contributing

Bug reports, hardware tests and code are all welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to start, and how
drivers stay safe for the hardware. The easiest way to help is to
[tell us](https://github.com/RubanTome/Prism/issues/new?template=hardware.yml) that a device marked 🧪 works for you.

## Credits

Prism stands on the work of others:

- [OpenRGB](https://openrgb.org) (GPL-2.0-or-later), by Adam Honse and its contributors: most drivers are ported from it.
- [PawnIO](https://pawnio.eu) by namazso, and [its modules](https://github.com/namazso/PawnIO.Modules): access to the
  memory bus and the processor sensors.
- [liquidctl](https://github.com/liquidctl/liquidctl): the captures its community shared documented the AORUS cooler.
- [AW3423DWF-SignalRGB-Plugin](https://github.com/Fefedu973/AW3423DWF-SignalRGB-Plugin) (GPL-2.0-or-later): the
  Alienware monitors.
- [aorus-rtx30-lcd](https://github.com/whiwoon/aorus-rtx30-lcd),
  [aorus-rtx3070-master-lcd-fix](https://github.com/Otm02/aorus-rtx3070-master-lcd-fix) and
  [AorusLcd](https://github.com/CodeTorchAI/AorusLcd) (MIT): the screen of the graphics card.
- The k10temp driver of Linux and
  [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor): sensors.

Prism is not affiliated with any of the brands named here. Their names belong to their owners.

## License

[GPL-3.0-or-later](LICENSE)
