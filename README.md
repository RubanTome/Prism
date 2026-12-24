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
| ASUS Aura USB motherboards, with their 12 V and ARGB headers | Working |
| Ducky One 2 RGB, One 2 RGB TKL, Shine 7 | Working |
| SteelSeries QcK Prism cloth mouse mats | Working |
| Gigabyte AORUS RTX 3070 Ti MASTER | Working |
| Gigabyte AORUS Liquid Cooler 240, 280, 360 | Working |
| Alienware AW2521HF and AW2521HFL monitors | Working |
| Corsair Vengeance RGB Pro and Pro SL DDR4 memory, on AMD boards | Working. Prism offers to install the [PawnIO](https://pawnio.eu) driver it needs |
| Logitech mice | Planned |
| Built-in updates, signed and installed when you agree | Working |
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
