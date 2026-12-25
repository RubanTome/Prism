<script lang="ts">
  import { t } from "./i18n";
  import { inSight, outline, PcRenderer, type Part, type View } from "./pc/pc";
  import type { Rgb } from "./types";

  interface Props {
    /** The part of the drawing that is shown: left, top, width and height. */
    box: [number, number, number, number];
    /** Colours of each group of lights, see ROWS in pc.ts. */
    rows: Rgb[][];
    parts: { part: Part; id: string; label: string }[];
    selected: string | null;
    onselect: (id: string | null) => void;
    /** Lets the wheel zoom. Not wanted in a page that scrolls. */
    wheel: boolean;
  }
  const { box, rows, parts, selected, onselect, wheel }: Props = $props();

  const HOME: View = { turn: 0.5, tilt: 0.17, zoom: 1 };
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const limit = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

  let view = $state.raw<View>(still ? HOME : { turn: HOME.turn + 1.1, tilt: 0.42, zoom: 0.86 });
  let failed = $state(false);
  let width = $state(0);
  let height = $state(0);
  let renderer = $state.raw<PcRenderer | null>(null);
  let grabbed = $state(false);

  const scale = $derived(Math.min(width / box[2], height / box[3]));
  const moved = $derived(Math.abs(view.turn - HOME.turn) + Math.abs(view.tilt - HOME.tilt) + Math.abs(view.zoom - 1) > 0.02);
  // The nearest part last, so that it is the one that gets the click.
  const hits = $derived(
    parts.map((p) => ({ ...p, ...outline(p.part, view) })).sort((a, b) => b.far - a.far),
  );

  function move(next: Partial<View>) {
    const { turn, tilt, zoom } = { ...view, ...next };
    view = { turn, tilt: limit(tilt, 0.03, 1.35), zoom: limit(zoom, 0.7, 2.6) };
  }

  let motion = 0;
  const stop = () => cancelAnimationFrame(motion);
  /** Runs `step` with the seconds since the last picture, until it returns false. */
  function animate(step: (seconds: number) => boolean) {
    stop();
    let last = performance.now();
    const next = (now: number) => {
      const seconds = Math.min(0.05, Math.max(0, now - last) / 1000);
      last = now;
      if (step(seconds)) motion = requestAnimationFrame(next);
    };
    motion = requestAnimationFrame(next);
  }

  function goHome() {
    // The short way round
    const full = Math.PI * 2;
    const turn = HOME.turn + ((((view.turn - HOME.turn + Math.PI) % full) + full) % full) - Math.PI;
    if (still) return move(HOME);
    move({ turn });
    animate((seconds) => {
      const part = 1 - Math.exp(-seconds * 5);
      const { turn, tilt, zoom } = view;
      move({ turn: turn + (HOME.turn - turn) * part, tilt: tilt + (HOME.tilt - tilt) * part, zoom: zoom + (1 - zoom) * part });
      if (Math.abs(view.turn - HOME.turn) + Math.abs(view.tilt - HOME.tilt) + Math.abs(view.zoom - 1) > 0.002) return true;
      view = HOME;
      return false;
    });
  }

  // Dragging turns the PC, and two fingers zoom.
  const fingers = new Map<number, { x: number; y: number }>();
  let travelled = 0;
  let speed = { turn: 0, tilt: 0, at: 0 };
  const spread = () => {
    const [a, b] = [...fingers.values()];
    return Math.hypot(a.x - b.x, a.y - b.y);
  };

  function down(e: PointerEvent) {
    if (e.button) return;
    stop();
    if (!fingers.size) travelled = 0;
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    speed = { turn: 0, tilt: 0, at: 0 };
  }

  function drag(e: PointerEvent) {
    const from = fingers.get(e.pointerId);
    if (!from) return;
    const to = { x: e.clientX, y: e.clientY };
    if (fingers.size > 1) {
      const before = spread();
      fingers.set(e.pointerId, to);
      travelled = 99;
      if (before > 0) move({ zoom: (view.zoom * spread()) / before });
      return;
    }
    fingers.set(e.pointerId, to);
    const [dx, dy] = [to.x - from.x, to.y - from.y];
    travelled += Math.abs(dx) + Math.abs(dy);
    if (travelled < 5) return;
    // Captured only now, or a simple click would never reach the part under it.
    if (!grabbed) (e.currentTarget as Element).setPointerCapture(e.pointerId);
    grabbed = true;
    const seconds = Math.max(0.004, (e.timeStamp - speed.at) / 1000);
    speed = { turn: (-dx * 0.0075) / seconds, tilt: (dy * 0.006) / seconds, at: e.timeStamp };
    move({ turn: view.turn - dx * 0.0075, tilt: view.tilt + dy * 0.006 });
  }

  function up(e: PointerEvent) {
    if (!fingers.delete(e.pointerId) || fingers.size) return;
    grabbed = false;
    if (still || !speed.at || e.type === "pointercancel" || e.timeStamp - speed.at > 60) return;
    // It keeps turning a little, like a heavy thing on a plate.
    let turn = limit(speed.turn, -7, 7);
    let tilt = limit(speed.tilt, -4, 4);
    animate((seconds) => {
      move({ turn: view.turn + turn * seconds, tilt: view.tilt + tilt * seconds });
      const slower = Math.exp(-seconds * 4);
      turn *= slower;
      tilt *= slower;
      return Math.abs(turn) + Math.abs(tilt) > 0.03;
    });
  }

  function key(e: KeyboardEvent) {
    const by: Record<string, Partial<View>> = {
      ArrowLeft: { turn: view.turn + 0.15 },
      ArrowRight: { turn: view.turn - 0.15 },
      ArrowUp: { tilt: view.tilt + 0.1 },
      ArrowDown: { tilt: view.tilt - 0.1 },
      "+": { zoom: view.zoom * 1.12 },
      "=": { zoom: view.zoom * 1.12 },
      "-": { zoom: view.zoom / 1.12 },
    };
    if (e.key === "Home") goHome();
    else if (by[e.key]) {
      stop();
      move(by[e.key]);
    } else return;
    e.preventDefault();
  }

  function zoomable(stage: HTMLElement) {
    if (!wheel) return;
    const turn = (e: WheelEvent) => {
      e.preventDefault();
      stop();
      move({ zoom: view.zoom * Math.exp(-limit(e.deltaY, -120, 120) * 0.0016) });
    };
    stage.addEventListener("wheel", turn, { passive: false });
    return () => stage.removeEventListener("wheel", turn);
  }

  function screen(canvas: HTMLCanvasElement) {
    let made: PcRenderer | null = null;
    const start = () =>
      made
        ?.load()
        .then(() => {
          if (renderer) return draw();
          renderer = made;
          if (!still) goHome();
        })
        .catch(fail);
    const fail = (error: unknown) => {
      console.error("Prism 3D:", error);
      failed = true;
    };
    const lost = (e: Event) => e.preventDefault();
    try {
      made = new PcRenderer(canvas);
    } catch (error) {
      // Outside of the attachment, which would run again.
      queueMicrotask(() => fail(error));
      return;
    }
    canvas.addEventListener("webglcontextlost", lost);
    canvas.addEventListener("webglcontextrestored", start);
    void start();
    return () => {
      stop();
      cancelAnimationFrame(asked);
      asked = 0;
      canvas.removeEventListener("webglcontextlost", lost);
      canvas.removeEventListener("webglcontextrestored", start);
      made?.close();
      made = null;
      renderer = null;
    };
  }

  let asked = 0;
  /** Many changes in one display frame make one picture. */
  function draw() {
    asked ||= requestAnimationFrame(() => {
      asked = 0;
      if (!renderer) return;
      const { canvas } = renderer;
      const sharp = Math.min(2, devicePixelRatio);
      const [w, h] = [Math.round(width * sharp), Math.round(height * sharp)];
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      const [left, top, wide, tall] = box;
      renderer.render(view, {
        scale: scale * sharp,
        x: ((width - wide * scale) / 2 - left * scale) * sharp,
        y: ((height - tall * scale) / 2 - top * scale) * sharp,
      });
    });
  }

  $effect(() => {
    void [view, width, height, box];
    if (renderer) draw();
  });
  // Still colours cost nothing: the picture stays as it is.
  $effect(() => {
    if (renderer?.paint(rows)) draw();
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={["stage", grabbed && "grabbed"]}
  role="group"
  aria-label={t.pcView}
  tabindex="0"
  bind:clientWidth={width}
  bind:clientHeight={height}
  onpointerdown={down}
  onpointermove={drag}
  onpointerup={up}
  onpointercancel={up}
  onkeydown={key}
  {@attach zoomable}
>
  <canvas {@attach screen}></canvas>
  {#if failed}<p>{t.noPcView}</p>{/if}
  <!-- The same choice exists as real buttons below the drawing -->
  <svg viewBox={box.join(" ")} aria-hidden="true">
    {#each hits as { part, id, label, d } (part)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <path
        class={[selected === id && "selected"]}
        style:pointer-events={inSight(view) ? "all" : "none"}
        {d}
        onclick={() => travelled < 5 && onselect(selected === id ? null : id)}
      >
        <title>{label}</title>
      </path>
    {/each}
  </svg>
</div>
{#if moved && renderer}
  <button class="home" title={t.resetView} aria-label={t.resetView} onclick={goHome}>
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M4 12a8 8 0 1 0 2.600-5.900 M4 4v4.500h4.500" />
    </svg>
  </button>
{/if}

<style>
  .stage {
    position: absolute;
    inset: 0;
    cursor: grab;
    /* Fingers can still scroll the page up and down. */
    touch-action: pan-y;
    border-radius: 16px;
  }
  .grabbed,
  .grabbed path {
    cursor: grabbing !important;
  }
  canvas,
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  canvas {
    /* A PC seen from close fades out instead of being cut. */
    mask: linear-gradient(#0000, #000 3% 97%, #0000), linear-gradient(90deg, #0000, #000 3% 97%, #0000);
    mask-composite: intersect;
  }
  .stage svg {
    pointer-events: none;
  }
  path {
    fill: transparent;
    stroke: transparent;
    stroke-width: 2;
    stroke-linejoin: round;
    cursor: pointer;
    transition: stroke 140ms;
  }
  .stage:not(.grabbed) path:hover {
    stroke: rgb(255 255 255 / 0.35);
  }
  .stage path.selected {
    stroke: #fff;
  }
  p {
    position: absolute;
    inset: 40% 20% auto;
    text-align: center;
  }
  .home {
    position: absolute;
    bottom: 8px;
    left: 8px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border: 0;
    border-radius: 50%;
    color: inherit;
    background: rgb(255 255 255 / 0.12);
    cursor: pointer;
  }
  .home:hover {
    background: rgb(255 255 255 / 0.22);
  }
  .home svg {
    position: static;
    width: 18px;
    height: 18px;
  }
  .home path {
    stroke: currentColor;
    stroke-width: 1.8;
  }
</style>
