# Prism

One Windows app for every RGB light in a gaming PC: same colors everywhere, low memory use, no vendor suites.

> **Early development.** Prism does not drive real hardware yet. It runs with demo devices and can list the
> lighting controllers it recognizes on your PC.

## Status

| Feature | State |
|---|---|
| Lighting engine with synchronized effects and per-device lighting | Working, demo devices only |
| Read-only hardware report | Working |
| Tray mode that frees the window's memory | Working |
| ASUS Aura, Corsair memory, Gigabyte graphics cards and coolers | Planned |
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

Work happens on branches such as `feat/asus-aura`, and pull request titles follow
[Conventional Commits](https://www.conventionalcommits.org). To request a device, open an issue with the report from
the Hardware page. It contains no serial numbers.

## License

[GPL-3.0-or-later](LICENSE). Device identifiers and protocols build on the work of
[OpenRGB](https://openrgb.org) (GPL-2.0-or-later).
