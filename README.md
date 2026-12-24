# Prism

One Windows app for every RGB light in a gaming PC: same colors everywhere, low memory use, no vendor suites.

> **Early development.** The hardware drivers are new and still being tried on real PCs. Close other lighting
> software first: two programs driving the same lights undo each other.

## Status

| Feature | State |
|---|---|
| Synchronized effects, palettes, your own saved modes | Working |
| Effects that follow the sound your PC plays | Working |
| Tray mode that frees the window's memory | Working |
| ASUS Aura USB motherboards, with their 12 V and ARGB headers | New, to be confirmed on hardware |
| Ducky One 2 RGB, One 2 RGB TKL, Shine 7 | New, to be confirmed on hardware |
| SteelSeries QcK Prism cloth mouse mats | New, to be confirmed on hardware |
| Gigabyte AORUS RTX 3070 Ti MASTER | New, to be confirmed on hardware |
| Gigabyte AORUS Liquid Cooler 240, 280, 360 | New, to be confirmed on hardware |
| Alienware AW2521HF and AW2521HFL monitors | New, to be confirmed on hardware |
| Corsair Vengeance RGB Pro and Pro SL DDR4 memory, on AMD boards | New, to be confirmed on hardware. Prism offers to install the [PawnIO](https://pawnio.eu) driver it needs |
| Logitech mice | Planned |
| Built-in updates | Planned |
| Home Assistant through MQTT | Planned |
| LCD screens on coolers and graphics cards | Planned, needs protocol research |

## Build

You need Windows 10 or 11, [Rust](https://rustup.rs) with the MSVC build tools, and Node.js 22 or later.

```sh
npm install
npm run tauri dev      # run the app
npm run tauri build    # build the installer
```

`npm run dev` opens the interface alone in a browser, with a simulated backend.

## Contributing

Work happens on branches such as `feat/aorus-cooler`, and pull request titles follow
[Conventional Commits](https://www.conventionalcommits.org). To request a device, open an issue with the report from
the Hardware page. It contains no serial numbers. Drivers never write to the permanent memory of a device.

## License

[GPL-3.0-or-later](LICENSE). Device identifiers and protocols build on the work of
[OpenRGB](https://openrgb.org) (GPL-2.0-or-later).
