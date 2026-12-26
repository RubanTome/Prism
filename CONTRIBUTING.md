# Contributing to Prism

Thank you for helping. Issues and pull requests are in English.

## Report a bug or ask for a device

Use the [issue forms](https://github.com/RubanTome/Prism/issues/new/choose). Paste the report from the **Hardware** page:
it says what Prism found and why something failed, without serial numbers.

Telling us that a device marked "Should work" in the [README](README.md#supported-hardware) does work is just as useful.

## Change the code

The [README](README.md#build-from-source) lists what to install and what each folder holds. You do not need any RGB
hardware: without supported devices, Prism runs with simulated ones.

1. Fork the repository, then create a branch from `main`, such as `feat/aorus-cooler` or `fix/tray-icon`.
2. Keep the change small and about one thing. For anything large, open an issue first.
3. Run the same checks as the CI:

   ```sh
   npm run check
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

   Rust needs the built interface: run `npm run build` once before.
4. Open a pull request. Its title follows [Conventional Commits](https://www.conventionalcommits.org), such as
   `feat(engine): add breathing effect`: it becomes the commit on `main`.

Texts of the interface are in `src/lib/i18n.ts`, always in English and French.

`src/card/simulate.ts` mirrors `crates/prism-core/src/effect.rs`: change both together.

The 3D objects in `src/lib/scene` come from a Blender script. After changing `models/scene.py`, run
`blender --background --factory-startup --python models/scene.py`. It also writes `models/scene.blend`, only to look at
the objects: changes made in that file do not reach the app.

## Write a driver

A wrong command can damage hardware for good. These rules are not negotiable:

- **Exact ids only.** Open a device only when its ids are known for certain. Never guess, never probe the memory bus or
  the bus of a graphics card for unknown devices.
- **Never save lighting** to the permanent memory of a device. If that is the only way to color it, leave it alone.
- **Never send** firmware, pump or fan commands.
- **Say where the protocol comes from** at the top of the file. Code ported from OpenRGB keeps its authors and its
  license.
- **Test the bytes.** Each driver is tested against a fake device (`FakeHid`), byte by byte.
- **Try it on the real device**, and say so in the pull request.

A driver implements `Provider`, which finds the hardware, and returns one `Device` for each. `ducky.rs` is a short
example. New USB ids also go in `family` in `scan.rs`, so that the Hardware page names them.

## License

By contributing, you agree that your work is released under [GPL-3.0-or-later](LICENSE).
