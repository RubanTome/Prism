<script lang="ts">
  import { css } from "./color";
  import { prism } from "./prism.svelte";

  // Drawn small and stretched: the picture is a blur, so full resolution would only cost memory.
  const WIDTH = 295;
  const HEIGHT = 190;
  const RAYS = 20;

  let canvas: HTMLCanvasElement;

  function quad(c: CanvasRenderingContext2D, x1: number, a: number, b: number, x2: number, d: number, e: number) {
    c.beginPath();
    c.moveTo(x1, a);
    c.lineTo(x2, d);
    c.lineTo(x2, e);
    c.lineTo(x1, b);
    c.fill();
  }

  $effect(() => {
    const { devices, frame } = prism;
    const c = canvas.getContext("2d")!;
    c.filter = "none";
    c.globalAlpha = 1;
    const wall = c.createRadialGradient(124, 86, 0, 124, 86, 220);
    wall.addColorStop(0, "#333c4c");
    wall.addColorStop(1, "#1b2029");
    c.fillStyle = wall;
    c.fillRect(0, 0, WIDTH, HEIGHT);

    c.filter = "blur(2px)";
    if (prism.lighting.power) {
      const beam = c.createLinearGradient(0, 0, 110, 0);
      beam.addColorStop(0, "rgb(255 255 255 / 0.04)");
      beam.addColorStop(1, "rgb(255 255 255 / 0.5)");
      c.fillStyle = beam;
      quad(c, -5, 118, 125, 110, 91.5, 96);
    }

    // Each ray shows a real LED: devices share the fan, and LEDs keep their relative position.
    c.globalAlpha = 0.62;
    for (let i = 0; i < RAYS && devices.length; i++) {
      const at = i / RAYS;
      const colors = frame[devices[Math.floor(at * devices.length)].id];
      if (!colors?.length) continue;
      c.fillStyle = css(colors[Math.floor(at * colors.length)]);
      const start = 90.5 + at * 7;
      const end = -15 + at * 225;
      quad(c, 110, start, start + 7 / RAYS, 310, end, end + 225 / RAYS);
    }
  });
</script>

<!-- White light enters the PC on the left and leaves it split into its real colours. -->
<canvas bind:this={canvas} width={WIDTH} height={HEIGHT} aria-hidden="true"></canvas>

<style>
  canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
