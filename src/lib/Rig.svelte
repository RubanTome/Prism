<script lang="ts">
  import { css } from "./color";
  import type { DeviceInfo, DeviceKind, Frame, Rgb } from "./types";

  interface Props {
    devices: DeviceInfo[];
    frame: Frame;
    /** Id of the device being edited, or null for all of them. */
    selected: string | null;
    label: (device: DeviceInfo) => string;
    onselect: (id: string | null) => void;
  }
  const { devices: all, frame, selected, label, onselect }: Props = $props();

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
  interface Shape {
    kind: DeviceKind;
    width: number;
    paths: string[];
    hit: string;
    /** Where each path sits along the LEDs, from 0 to 1. Evenly spread by default. */
    at?: number[];
  }
  const inside: Shape[] = [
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
  const mousepad: Shape = {
    kind: "mousepad",
    width: 5,
    paths: ["M508 750 H636 a14 14 0 0 0 14 -14 V682", "M650 682 V628 a14 14 0 0 0 -14 -14 H508"],
    hit: "M494 610h160v144H494Z",
  };
  // Seen from the front: the lights are on its back and shine around it.
  const monitor: Shape = {
    kind: "monitor",
    width: 10,
    paths: [
      ...range(3).map((i) => `M${700 + i * 82} 302 h82`),
      "M946 302 a14 14 0 0 1 14 14 V452 a14 14 0 0 1 -14 14",
      ...range(3).map((i) => `M${946 - i * 82} 466 h-82`),
      "M700 466 a14 14 0 0 1 -14 -14 V316 a14 14 0 0 1 14 -14",
    ],
    hit: "M680 296h286v176H680Z",
  };
  const SCREEN = { x: 693, y: 309, width: 260, height: 146 };

  // Key widths of an ANSI keyboard, in key units; negative numbers are gaps.
  const main = [
    [1, -1, 1, 1, 1, 1, -0.5, 1, 1, 1, 1, -0.5, 1, 1, 1, 1],
    [...Array<number>(13).fill(1), 2],
    [1.5, ...Array<number>(12).fill(1), 1.5],
    [1.75, ...Array<number>(11).fill(1), 2.25],
    [2.25, ...Array<number>(10).fill(1), 2.75],
    [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25],
  ];
  const navigation = [[1, 1, 1], [1, 1, 1], [1, 1, 1], [], [-1, 1], [1, 1, 1]];
  const numpad = [[1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1], [2, 1, 1]];
  const UNIT = 18.5;
  const KEYS_RIGHT = 468;

  /** The keyboard, with a numpad when it has enough LEDs. They are numbered by columns of six. */
  function keyboard(leds: number): Shape {
    const full = leds >= 120;
    const units = full ? 22.5 : 18.25;
    const columns = full ? 22 : 18;
    const left = KEYS_RIGHT - units * UNIT;
    const paths: string[] = [];
    const at: number[] = [];
    main.forEach((_, row) => {
      const y = 624 + (row + (row ? 0.25 : 0)) * UNIT;
      for (const [start, keys] of [[0, main[row]], [15.25, navigation[row]], ...(full ? [[18.5, numpad[row]] as const] : [])] as const) {
        let x = start;
        for (const key of keys) {
          const size = Math.abs(key);
          if (key > 0) {
            const w = size * UNIT - 9;
            paths.push(`M${(left + x * UNIT + 4.5).toFixed(1)} ${y + 2} h${w} a2.5 2.5 0 0 1 2.5 2.5 v9 a2.5 2.5 0 0 1 -2.5 2.5 h${-w} a2.5 2.5 0 0 1 -2.5 -2.5 v-9 a2.5 2.5 0 0 1 2.5 -2.5Z`);
            const column = Math.min(columns - 1, Math.floor(((x + size / 2) / units) * columns));
            at.push((column * 6 + row + 0.5) / (columns * 6));
          }
          x += size;
        }
      }
    });
    const x = left - 10;
    return { kind: "keyboard", width: 2, paths, at, hit: `M${x} 610H478V754H${x}Z` };
  }

  // Rebuilt only when the number of LEDs changes, not with every frame.
  const keyLeds = $derived(all.find((d) => d.kind === "keyboard")?.zones.reduce((sum, z) => sum + z.leds, 0) ?? 0);
  const keys = $derived(keyboard(keyLeds));
  const board = $derived(KEYS_RIGHT + 10 - parseFloat(keys.hit.slice(1)));

  const has = (kind: DeviceKind) => all.some((d) => d.kind === kind);
  const desk = $derived(has("keyboard") || has("mousepad"));
  const height = $derived(desk ? 776 : 590);
  const width = $derived(has("monitor") ? 960 : 650);
  /** Centres what lies on the desk between the PC and the monitor. */
  const shift = $derived(has("monitor") ? 110 : 0);

  const pick = (colors: Rgb[], at: number) => css(colors[Math.floor(at * colors.length)]);

  // Devices of the same kind share its drawing: each ARGB header gets some of the fans.
  const drawn = $derived(
    [...inside, keys, mousepad, monitor].flatMap((shape) => {
      const devices = all.filter((d) => d.kind === shape.kind);
      const device = devices.find((d) => d.id === selected) ?? devices[0];
      if (!device) return [];
      const groups = shape.kind === "case" ? fans.length : 1;
      const size = shape.paths.length / groups;
      return [
        {
          ...shape,
          device,
          shift: shape.kind === "keyboard" || shape.kind === "mousepad" ? shift : 0,
          lights: shape.paths.map((d, i) => {
            const at = shape.at?.[i] ?? (devices.length > 1 ? (i % size) / size : i / shape.paths.length);
            return { d, color: pick(frame[devices[Math.floor(i / size) % devices.length].id] ?? [], at) };
          }),
        },
      ];
    }),
  );
  const screen = $derived(drawn.find((d) => d.kind === "monitor")?.lights ?? []);

  // The glow is drawn small and stretched: it is a blur, so nothing is lost.
  const GLOW = 0.3;
  let glow: HTMLCanvasElement;
  const traced = new Map<string, Path2D>();

  $effect(() => {
    const c = glow.getContext("2d")!;
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, glow.width, glow.height);
    c.lineCap = "round";
    for (const { width, lights, shift } of drawn) {
      c.setTransform(GLOW, 0, 0, GLOW, (shift - 30) * GLOW, -10 * GLOW);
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

<!-- Three layers, because Safari misplaces a blurred canvas inside an SVG. -->
<div class="rig" style:--width={width} style:--height={height}>
<svg viewBox="30 10 {width} {height}" aria-hidden="true">
  <defs>
    <linearGradient id="shell" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity="0.5" />
      <stop offset="0.35" stop-color="#fff" stop-opacity="0.08" />
      <stop offset="1" stop-color="#fff" stop-opacity="0.28" />
    </linearGradient>
    <linearGradient id="sheen" x1="0" y1="0" x2="0.8" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity="0.13" />
      <stop offset="0.42" stop-color="#fff" stop-opacity="0.03" />
      <stop offset="0.43" stop-color="#fff" stop-opacity="0" />
    </linearGradient>
    <linearGradient id="metal" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#1b212c" />
      <stop offset="0.45" stop-color="#39434f" />
      <stop offset="1" stop-color="#161b25" />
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
  <g transform="translate({shift})">
    {#if has("keyboard")}
      <rect x={478 - board} y="610" width={board} height="144" rx="13" fill="#0c0f15" stroke="url(#shell)" stroke-width="2" />
      <rect x={484 - board} y="616" width={board - 12} height="126" rx="8" fill="#05070a" />
    {/if}
    {#if has("mousepad")}
      <rect x="494" y="610" width="160" height="144" rx="18" fill="#0c0f15" stroke="url(#shell)" stroke-width="2" />
      <rect x="556" y="652" width="36" height="60" rx="18" fill="#232a37" />
      <path d="M574 652v24 M556 678h36" stroke="#0c0f15" stroke-width="1.5" />
      <rect x="571.5" y="660" width="5" height="12" rx="2.5" fill="#5a667a" />
    {/if}
  </g>
  {#if has("monitor")}
    <path d="M806 460h34l5 122h-44Z" fill="url(#metal)" />
    <path d="M758 584h130a22 12 0 0 1 22 12H736a22 12 0 0 1 22-12Z" fill="#232a37" stroke="url(#shell)" stroke-width="1.5" />
  {/if}
  <circle cx="262" cy="196" r="42" fill="#0a0d12" />
  <path d="M262 172 L284 212 H240 Z" fill="none" stroke="#fff" stroke-opacity="0.75" stroke-width="3" stroke-linejoin="round" />

  <!-- The same lights twice: a soft glow, then the sharp LEDs -->
</svg>
<canvas bind:this={glow} width={width * GLOW} height={height * GLOW}></canvas>
<svg viewBox="30 10 {width} {height}" role="group">
  <g fill="none" stroke-linecap="round">
    {#each drawn as { kind, width, lights, shift } (kind)}
      <g stroke-width={width} class={kind} transform={shift ? `translate(${shift})` : undefined}>
        {#each lights as { d, color } (d)}<path {d} stroke={color} />{/each}
      </g>
    {/each}
  </g>

  {#if screen.length}
    <!-- In front of its own lights. The picture on it splits white light into their colours. -->
    <rect x="686" y="302" width="274" height="164" rx="11" fill="#07090d" stroke="#2b3342" stroke-width="1.5" />
    <svg {...SCREEN} viewBox="0 0 260 146">
      <rect width="260" height="146" rx="4" fill="#141a25" />
      <path d="M0 98 L104 74" stroke="#fff" stroke-opacity="0.85" stroke-width="2.5" />
      {#each screen as { color }, i (i)}
        <path d="M134 {66 + i * 1.8} L262 {48 + i * 12} v12.5 L134 {67.8 + i * 1.8}Z" fill={color} fill-opacity={0.95 - (i % 2) * 0.22} />
      {/each}
      <path d="M121 36 L157 100 H85Z" fill="#1d2532" fill-opacity="0.92" stroke="#fff" stroke-opacity="0.85" stroke-width="2.5" stroke-linejoin="round" />
      <rect width="260" height="146" rx="4" fill="url(#sheen)" />
    </svg>
    <path d="M817 460.5h12" stroke="#7c889b" stroke-width="2" stroke-linecap="round" />
  {/if}

  <!-- The same choice exists as real buttons below the drawing -->
  {#each drawn as { kind, hit, device, shift } (kind)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <path
      class={["hit", selected === device.id && "selected"]}
      d={hit}
      transform={shift ? `translate(${shift})` : undefined}
      onclick={() => onselect(selected === device.id ? null : device.id)}
    >
      <title>{label(device)}</title>
    </path>
  {/each}
</svg>
</div>

<style>
  .rig {
    position: relative;
    container-type: size;
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  .rig > * {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  canvas {
    object-fit: contain;
    pointer-events: none;
    /* 13 units of the drawing, whatever its size. */
    filter: blur(calc(13 * min(100cqw / var(--width), 100cqh / var(--height))));
  }
  /* Each key is a dark cap with light around it. */
  .keyboard {
    fill: #1a202b;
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
