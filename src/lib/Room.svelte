<script lang="ts">
  import { onSlabsChanged, slabs } from "./glass";
  import { prism } from "./prism.svelte";
  import { RAYS, RoomRenderer } from "./room";

  // Each ray shows a real LED: devices share the fan, and LEDs keep their relative position.
  const rays = $derived.by(() => {
    const { devices, frame } = prism;
    return Array.from({ length: RAYS }, (_, i) => {
      const at = i / RAYS;
      const colors = frame[devices[Math.floor(at * devices.length)]?.id] ?? [];
      return colors[Math.floor(at * colors.length)];
    });
  });

  let draw = $state.raw(() => {});

  function wall(canvas: HTMLCanvasElement) {
    let renderer: RoomRenderer;
    try {
      renderer = new RoomRenderer(canvas);
    } catch (error) {
      // The wall from the styles stays, without its rays.
      console.error("Prism wall:", error);
      return;
    }
    let asked = 0;
    const ask = () => {
      asked ||= requestAnimationFrame(() => {
        asked = 0;
        renderer.render(prism.lighting.power, rays, slabs);
      });
    };
    const lost = (e: Event) => e.preventDefault();
    const restored = () => {
      renderer.load();
      ask();
    };
    canvas.addEventListener("webglcontextlost", lost);
    canvas.addEventListener("webglcontextrestored", restored);
    addEventListener("resize", ask);
    const forget = onSlabsChanged(ask);
    queueMicrotask(() => (draw = ask));
    return () => {
      cancelAnimationFrame(asked);
      canvas.removeEventListener("webglcontextlost", lost);
      canvas.removeEventListener("webglcontextrestored", restored);
      removeEventListener("resize", ask);
      forget();
    };
  }

  $effect(() => {
    void [rays, prism.lighting.power];
    draw();
  });
</script>

<!-- White light enters the PC on the left and leaves it split into its real colours. -->
<canvas {@attach wall} aria-hidden="true"></canvas>

<style>
  canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    background: radial-gradient(circle at 42% 45%, var(--wall-lit), var(--wall) 75%);
  }
</style>
