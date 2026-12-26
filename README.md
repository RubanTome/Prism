# Prism

One Windows app for every RGB light in a gaming PC: same colors everywhere, low memory use, no vendor suites.

> **Early development.** The drivers work on the PC they were made for; other models of the same families are still
> to be confirmed. Close other lighting software first: two programs driving the same lights undo each other.

## Status

| Feature | State |
|---|---|
| Synchronized effects, palettes, your own saved modes | Working |
| Effects that follow the sound your PC plays | Working |
| Tray mode that frees the window's memory | Working |
| Starting with Windows, straight in the tray | Working, in Settings |
| ASUS Aura USB motherboards, with their 12 V and ARGB headers | Working |
| Ducky One 2 RGB, One 2 RGB TKL, Shine 7 | Working |
| SteelSeries QcK Prism cloth mouse mats | Working |
| Gigabyte AORUS RTX 3070 Ti MASTER | Working |
| Gigabyte AORUS Liquid Cooler 240, 280, 360 | Working |
| Alienware AW2521HF and AW2521HFL monitors | Working |
| Corsair Vengeance RGB Pro and Pro SL DDR4 memory, on AMD boards | Working. Prism offers to install the [PawnIO](https://pawnio.eu) driver it needs |
| Logitech mice | Planned |
| Built-in updates, signed and installed when you agree | Working |
| [Home Assistant](#home-assistant) through MQTT | Works with a test broker, to be confirmed on a full installation |
| Screens of the two AORUS devices above: the looks of the maker, pictures, text | Written from captures and other projects, to be confirmed on the devices. The processor temperature needs a Ryzen, PawnIO and administrator rights |

## Home Assistant

Prism announces itself through [MQTT discovery](https://www.home-assistant.io/integrations/mqtt/#mqtt-discovery), so
there is nothing to install in Home Assistant besides its MQTT integration.

1. Set up an MQTT broker. With Home Assistant OS, install the Mosquitto broker app (formerly add-on). With Home
   Assistant in Docker, run [Mosquitto](https://hub.docker.com/_/eclipse-mosquitto) in a container next to it.
2. Create a login for Prism in the broker, and add the MQTT integration under Settings > Devices & services.
3. In Prism, open Settings, then enter the address of the broker, its port (usually 1883) and that login.

You get one light for everything and one per device, with colors, brightness, effects and your saved modes, plus the
effect speed and a button that syncs all devices. The lights show as unavailable while the PC is off.

Each small screen adds a list that chooses what it shows, its temperature, and the picture it holds. Readings arrive
every 30 seconds at most, because Home Assistant writes every value to its disk.

### Dashboard card

The Prism card shows the PC and the desk in 3D with their colors, and changes one device or all of them. Home Assistant
does not know the color of each LED, so the card plays the effects by itself. Since Prism 0.12 it also shows the small
screens and changes their settings. Pictures are still chosen in Prism, on the PC.

1. Take `prism-card.js` from the [latest release](https://github.com/RubanTome/Prism/releases/latest), or build it with
   `npm run build:card`.
2. Copy it to the `www` folder next to `configuration.yaml`. If you had to create this folder, restart Home Assistant.
3. Under Settings > Dashboards, open the menu, then Resources, and add `/local/prism-card.js` as a JavaScript module.
4. Reload the page, edit a dashboard, and add the Prism card. In YAML: `type: custom:prism-card`.

To update it, replace the file, then change the address of the resource to `/local/prism-card.js?v=2` (then 3, and so
on) so that browsers load the new one. The cards on your dashboards stay as they are.

`npm run dev:card` shows the card with a pretend Home Assistant at `http://localhost:1421/card.html`.

### Security

Prism connects without TLS: keep the broker on your home network, and use the remote access of Home Assistant from
outside. Windows encrypts the saved password.

## Build

You need Windows 10 or 11, [Rust](https://rustup.rs) with the MSVC build tools, and Node.js 22 or later.

```sh
npm install
npm run tauri dev      # run the app
npm run tauri build    # build the installer
```

`npm run dev` opens the interface alone in a browser, with a simulated backend.

The 3D objects in `src/lib/scene` are built, and their light baked, by a Blender script. After changing
`models/scene.py`, run `blender --background --factory-startup --python models/scene.py`. It also writes
`models/scene.blend`, to look at the objects in Blender: changes made in that file do not reach the app.

## Contributing

Work happens on branches such as `feat/aorus-cooler`, and pull request titles follow
[Conventional Commits](https://www.conventionalcommits.org). To request a device, open an issue with the report from
the Hardware page. It contains no serial numbers. Drivers never write lighting to the permanent memory of a device:
only the pictures you send to a screen are stored in it.

## License

[GPL-3.0-or-later](LICENSE). Device identifiers and protocols build on the work of
[OpenRGB](https://openrgb.org) (GPL-2.0-or-later). The screen of the graphics card builds on
[aorus-rtx30-lcd](https://github.com/whiwoon/aorus-rtx30-lcd),
[aorus-rtx3070-master-lcd-fix](https://github.com/Otm02/aorus-rtx3070-master-lcd-fix) and
[AorusLcd](https://github.com/CodeTorchAI/AorusLcd) (MIT).
