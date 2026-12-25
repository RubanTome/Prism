import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

/** Builds the Home Assistant card: one file, styles included. */
export default defineConfig({
  plugins: [svelte({ emitCss: false, compilerOptions: { css: "injected" } })],
  // The 3D model, see models/scene.py.
  assetsInclude: ["**/*.bin"],
  server: { port: 1421, strictPort: true, open: false },
  build: {
    target: "es2022",
    outDir: "dist-card",
    lib: { entry: "src/card/main.ts", formats: ["es"], fileName: () => "prism-card.js" },
  },
});
