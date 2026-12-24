<script lang="ts">
  import { css } from "./color";
  import { prism } from "./prism.svelte";
  import type { DeviceKind, Rgb } from "./types";

  /** SVG arc number `i` of `n` around a circle, with a small gap between arcs. */
  function arc(cx: number, cy: number, r: number, i: number, n: number) {
    const at = (turn: number) => {
      const angle = turn * Math.PI * 2 - Math.PI / 2;
      return `${(cx + r * Math.cos(angle)).toFixed(1)} ${(cy + r * Math.sin(angle)).toFixed(1)}`;
    };
    return `M${at((i + 0.08) / n)} A${r} ${r} 0 0 1 ${at((i + 0.92) / n)}`;
  }

  const range = (n: number) => Array.from({ length: n }, (_, i) => i);
  const fans = [140, 305, 470];

  // Fixed drawing slots. Colours are sampled, so any LED count fits.
  const inside: { kind: DeviceKind; width: number; paths: string[]; hit: string }[] = [
    {
      kind: "motherboard",
      width: 7,
      paths: range(8).map((i) => `M116 ${92 + i * 25} v19`),
      hit: "M94 74h86v216H94Z",
    },
    {
      kind: "cooler",
      width: 9,
      paths: range(16).map((i) => arc(262, 196, 56, i, 16)),
      hit: "M194 196a68 68 0 1 0 136 0a68 68 0 1 0-136 0",
    },
    {
      kind: "memory",
      width: 9,
      paths: range(4).flatMap((s) => range(5).map((i) => `M${362 + s * 21} ${112 + i * 34} v28`)),
      hit: "M348 96h92v196h-92Z",
    },
    {
      kind: "gpu",
      width: 7,
      paths: range(12).map((i) => `M${116 + i * 29} 352 h23`),
      hit: "M96 334h378v116H96Z",
    },
    {
      kind: "case",
      width: 9,
      paths: fans.flatMap((y) => range(8).map((i) => arc(556, y, 60, i, 8))),
      hit: "M484 66h144v478H484Z",
    },
  ];
  const onDesk: typeof inside = [
    {
      kind: "keyboard",
      width: 9,
      paths: range(18).map((i) => `M${136 + i * 17.5} 648 v36`),
      hit: "M112 624h342v84H112Z",
    },
    {
      kind: "mousepad",
      width: 6,
      paths: ["M480 708 h140 a14 14 0 0 0 14 -14 V666", "M634 666 V638 a14 14 0 0 0 -14 -14 H480"],
      hit: "M470 614h174v104H470Z",
    },
    {
      kind: "monitor",
      width: 9,
      paths: range(8).map((i) => arc(806, 384, 30, i, 8)),
      hit: "M690 292h232v184H690Z",
    },
  ];

  const has = (kind: DeviceKind) => prism.devices.some((d) => d.kind === kind);
  const desk = $derived(has("keyboard") || has("mousepad"));
  const height = $derived(desk ? 730 : 590);
  const width = $derived(has("monitor") ? 910 : 650);

  /** Evenly spaced colours of a device. */
  const pick = (colors: Rgb[], i: number, n: number) => css(colors[Math.floor((i * colors.length) / n)]);

  // Devices of the same kind share its drawing: each ARGB header gets some of the fans.
  const drawn = $derived(
    [...inside, ...onDesk].flatMap((shape) => {
      const devices = prism.devices.filter((d) => d.kind === shape.kind);
      const device = devices.find((d) => d.id === prism.selected) ?? devices[0];
      if (!device) return [];
      const groups = shape.kind === "case" ? fans.length : 1;
      const size = shape.paths.length / groups;
      return [
        {
          ...shape,
          device,
          lights: shape.paths.map((d, i) => ({
            d,
            color: pick(prism.frame[devices[Math.floor(i / size) % devices.length].id] ?? [], devices.length > 1 ? i % size : i, devices.length > 1 ? size : shape.paths.length),
          })),
        },
      ];
    }),
  );

  // The glow is drawn small and stretched: it is a blur, so nothing is lost.
  const GLOW = 0.3;
  let glow: HTMLCanvasElement;
  const traced = new Map<string, Path2D>();

  $effect(() => {
    const c = glow.getContext("2d")!;
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, glow.width, glow.height);
    c.setTransform(GLOW, 0, 0, GLOW, -30 * GLOW, -10 * GLOW);
    c.lineCap = "round";
    for (const { width, lights } of drawn) {
      c.lineWidth = width * 2.6;
      for (const { d, color } of lights) {
        let path = traced.get(d);
        if (!path) traced.set(d, (path = new Path2D(d)));
        c.strokeStyle = color;
        c.stroke(path);
      }
    }
  });
</script>

<svg class="rig" viewBox="30 10 {width} {height}" role="group">
  <defs>
    <linearGradient id="shell" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity="0.5" />
      <stop offset="0.35" stop-color="#fff" stop-opacity="0.08" />
      <stop offset="1" stop-color="#fff" stop-opacity="0.28" />
    </linearGradient>
  </defs>

  <!-- Case and unlit parts -->
  <path d="M110 586h80v10h-80Z M520 586h80v10h-80Z" fill="#0c0f15" />
  <rect x="56" y="30" width="598" height="556" rx="34" fill="#0c0f15" fill-opacity="0.9" stroke="url(#shell)" stroke-width="2.5" />
  <g fill="#1b212c">
    <rect x="84" y="62" width="380" height="428" rx="12" fill="#161b25" />
    <rect x="96" y="76" width="72" height="212" rx="10" />
    <rect x="184" y="76" width="152" height="30" rx="8" />
    <circle cx="262" cy="196" r="66" />
    {#each range(4) as s (s)}<rect x={355 + s * 21} y="100" width="14" height="188" rx="4" />{/each}
    <rect x="96" y="336" width="376" height="112" rx="14" fill="#232a37" />
    {#each [160, 268, 376] as x (x)}<circle cx={x} cy="406" r="32" fill="#161b25" /><circle cx={x} cy="406" r="9" fill="#2b3342" />{/each}
    <rect x="84" y="508" width="380" height="58" rx="10" />
    {#each fans as y (y)}
      <circle cx="556" cy={y} r="71" />
      {#each range(7) as b (b)}
        <path d="M556 {y - 14} Q584 {y - 34} 570 {y - 52} Q556 {y - 56} 545 {y - 50} Q560 {y - 32} 548 {y - 12}Z" fill="#2b3342" transform="rotate({(b * 360) / 7} 556 {y})" />
      {/each}
      <circle cx="556" cy={y} r="15" fill="#10141b" />
    {/each}
  </g>
  {#if has("keyboard")}<rect x="112" y="624" width="342" height="84" rx="14" fill="#0c0f15" stroke="url(#shell)" stroke-width="2" />{/if}
  {#if has("mousepad")}
    <rect x="474" y="618" width="166" height="96" rx="18" fill="#0c0f15" stroke="url(#shell)" stroke-width="2" />
    <rect x="543" y="642" width="28" height="46" rx="14" fill="#232a37" />
  {/if}
  {#if has("monitor")}
    <!-- Seen from behind, where its lights are -->
    <path d="M794 470h24l10 112h52a7 7 0 0 1 0 14H732a7 7 0 0 1 0-14h52Z" fill="#1b212c" />
    <rect x="694" y="296" width="224" height="176" rx="16" fill="#0c0f15" stroke="url(#shell)" stroke-width="2.5" />
    <circle cx="806" cy="384" r="38" fill="#1b212c" />
  {/if}
  <circle cx="262" cy="196" r="42" fill="#0a0d12" />
  <path d="M262 172 L284 212 H240 Z" fill="none" stroke="#fff" stroke-opacity="0.75" stroke-width="3" stroke-linejoin="round" />

  <!-- The same lights twice: a soft glow, then the sharp LEDs -->
  <foreignObject x="30" y="10" {width} {height}>
    <canvas bind:this={glow} width={width * GLOW} height={height * GLOW}></canvas>
  </foreignObject>
  <g fill="none" stroke-linecap="round">
    {#each drawn as { kind, width, lights } (kind)}
      <g stroke-width={width}>
        {#each lights as { d, color } (d)}<path {d} stroke={color} />{/each}
      </g>
    {/each}
  </g>

  <!-- The same choice exists as real buttons below the drawing -->
  {#each drawn as { kind, hit, device } (kind)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <path
      class={["hit", prism.selected === device.id && "selected"]}
      d={hit}
      onclick={() => (prism.selected = prism.selected === device.id ? null : device.id)}
    >
      <title>{prism.label(device)}</title>
    </path>
  {/each}
</svg>

<style>
  .rig {
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    filter: blur(13px);
  }
  .hit {
    fill: transparent;
    stroke: transparent;
    stroke-width: 2.5;
    stroke-linejoin: round;
    cursor: pointer;
    transition: stroke 140ms;
  }
  .hit:hover {
    stroke: rgb(255 255 255 / 0.4);
  }
  .hit.selected {
    stroke: #fff;
  }
</style>
