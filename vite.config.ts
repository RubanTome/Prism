import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  // The 3D model, see models/scene.py.
  assetsInclude: ["**/*.bin"],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  // WebView2 is evergreen, so there is no older browser to support.
  build: { target: "esnext" },
});
