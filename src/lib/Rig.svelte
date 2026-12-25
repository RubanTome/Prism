<script lang="ts">
  import { t } from "./i18n";
  import { home, inSight, lowest, outline, place, SceneRenderer, type Area, type ModelId, type View } from "./scene/scene";
  import type { Face } from "./screens.svelte";
  import type { DeviceInfo, DeviceKind, Frame } from "./types";

  interface Props {
    devices: DeviceInfo[];
    frame: Frame;
    /** Id of the device being edited, or null for all of them. */
    selected: string | null;
    label: (device: DeviceInfo) => string;
    onselect: (id: string | null) => void;
    /** What the small screens show, by device. */
    faces?: Record<string, Face>;
    /** Lets the wheel zoom. Not wanted in a page that scrolls. */
    wheel?: boolean;
  }
  const { devices, frame, selected, label, onselect, faces, wheel = false }: Props = $props();

  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const limit = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

  // ---- What is drawn, and where ----

  const has = (kind: DeviceKind) => devices.some((d) => d.kind === kind);
  /** The device drawn for a kind: the selected one when there are several. */
  const shownDevice = (kind: DeviceKind) => devices.find((d) => d.kind === kind && d.id === selected) ?? devices.find((d) => d.kind === kind);
  const colors = (kind: DeviceKind) => frame[shownDevice(kind)?.id ?? ""] ?? [];

  const FANS = 3;
  // Lights in the order of the rows of the scene: each ARGB header gets some of the fans.
  const rows = $derived.by(() => {
    const headers = devices.filter((d) => d.kind === "case");
    const fans = Array.from({ length: FANS }, (_, i) => {
      const all = frame[headers[i % headers.length]?.id] ?? [];
      const at = (part: number) => Math.floor((part / FANS) * all.length);
      return headers.length > 1 || all.length < FANS ? all : all.slice(at(i), at(i + 1));
    });
    return [...(["motherboard", "cooler", "memory", "gpu"] as const).map(colors), ...fans, ...(["keyboard", "mousepad", "monitor"] as const).map(colors)];
  });

  // A keyboard has a numpad when it has enough LEDs.
  const keys = $derived(shownDevice("keyboard")?.zones.reduce((sum, z) => sum + z.leds, 0) ?? 0);
  const width = $derived(has("monitor") ? 960 : 650);
  const height = $derived(has("keyboard") || has("mousepad") ? 776 : 590);

  /** Every object has an area of its own, so none can hide another. */
  const areas = $derived.by(() => {
    const list: { id: ModelId; area: Area }[] = [{ id: "pc", area: [12, 12, has("monitor") ? 566 : 626, 560] }];
    if (has("monitor")) list.push({ id: "monitor", area: [600, 210, 348, 356] });
    const desk: [ModelId, number][] = [];
    if (has("keyboard")) desk.push([keys >= 120 ? "keyboardFull" : "keyboard", width > 800 ? 440 : 376]);
    if (has("mousepad")) desk.push(["mousepad", width > 800 ? 260 : 230]);
    let left = (width - desk.reduce((sum, [, wide]) => sum + wide, 0) - 20 * (desk.length - 1)) / 2;
    for (const [id, wide] of desk) {
      list.push({ id, area: [left, 592, wide, 172] });
      left += wide + 20;
    }
    return list;
  });

  // ---- How it is seen ----

  const FIRST = { turn: 1.1, tilt: 0.25 };
  const ids: ModelId[] = ["pc", "monitor", "keyboard", "keyboardFull", "mousepad"];
  let views = $state.raw(
    Object.fromEntries(ids.map((id) => [id, still ? home(id) : { ...home(id), turn: home(id).turn + FIRST.turn, tilt: home(id).tilt + FIRST.tilt }])) as Record<ModelId, View>,
  );
  /** Zoomed this much, an object is alone in the middle. */
  const ALONE = 1.4;
  /** The object that is looked at from close: the others fade away. */
  const near = $derived(areas.find(({ id }) => views[id].zoom > 1)?.id ?? null);
  const alone = $derived(near ? limit((views[near].zoom - 1) / (ALONE - 1), 0, 1) : 0);
  let last = $state<ModelId>("pc");

  const placed = $derived(
    areas
      .map(({ id, area }) => {
        const view = views[id];
        const part = id === near ? alone : 0;
        const all: Area = [16, 16, width - 32, height - 32];
        const at = place(id, view, area.map((v, i) => v + (all[i] - v) * part) as Area);
        const closer = Math.max(1, view.zoom / ALONE);
        // Closer around the middle of the drawing
        const about = (v: number, middle: number) => middle + (v - middle) * closer;
        return {
          id,
          view,
          at: { x: about(at.x, width / 2), y: about(at.y, height / 2), size: at.size * closer },
          fade: near && id !== near ? 1 - alone : 1,
        };
      })
      .sort((a, b) => Number(a.id === near) - Number(b.id === near)),
  );
  const far = (id: ModelId) => {
    const [a, b] = [views[id], home(id)];
    return Math.abs(a.turn - b.turn) + Math.abs(a.tilt - b.tilt) + Math.abs(a.zoom - 1);
  };
  const moved = $derived(areas.some(({ id }) => far(id) > 0.02));

  const PARTS: DeviceKind[] = ["motherboard", "cooler", "memory", "gpu", "case"];
  // The nearest part last, so that it is the one that gets the click.
  const hits = $derived(
    placed.flatMap(({ id, view, at, fade }) => {
      const kinds: [DeviceKind, string][] = id === "pc" ? PARTS.map((k) => [k, k]) : [[id === "keyboardFull" ? "keyboard" : (id as DeviceKind), id]];
      return kinds
        .flatMap(([kind, part]) => {
          const device = shownDevice(kind);
          return device ? [{ kind, device, open: fade > 0.5 && (id !== "pc" || inSight(view)), fade, ...outline(id, part, view, at) }] : [];
        })
        .sort((a, b) => b.far - a.far);
    }),
  );

  function move(id: ModelId, next: Partial<View>) {
    const { turn, tilt, zoom } = { ...views[id], ...next };
    views = { ...views, [id]: { turn, tilt: limit(tilt, lowest(id), 1.4), zoom: limit(zoom, 1, 3) } };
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

  /** Moves some objects softly to a view, all at once. */
  function glide(to: Partial<Record<ModelId, View>>) {
    const full = Math.PI * 2;
    const list = Object.entries(to) as [ModelId, View][];
    for (const [id, view] of list) {
      if (still) move(id, view);
      // The short way round
      else move(id, { turn: view.turn + ((((views[id].turn - view.turn + Math.PI) % full) + full) % full) - Math.PI });
    }
    if (still) return stop();
    animate((seconds) => {
      const part = 1 - Math.exp(-seconds * 5);
      let left = 0;
      for (const [id, goal] of list) {
        const { turn, tilt, zoom } = views[id];
        const gap = Math.abs(goal.turn - turn) + Math.abs(goal.tilt - tilt) + Math.abs(goal.zoom - zoom);
        left = Math.max(left, gap);
        if (gap < 0.003) move(id, goal);
        else move(id, { turn: turn + (goal.turn - turn) * part, tilt: tilt + (goal.tilt - tilt) * part, zoom: zoom + (goal.zoom - zoom) * part });
      }
      return left >= 0.003;
    });
  }
  const goHome = () => glide(Object.fromEntries(areas.map(({ id }) => [id, home(id)])));

  // ---- Mouse, fingers and keys ----

  let stage: HTMLElement;
  let wide = $state(0);
  let tall = $state(0);
  const scale = $derived(Math.min(wide / width, tall / height));

  /** The object under the pointer: the only one left, or the one whose area is nearest. */
  function under(e: MouseEvent): ModelId {
    if (near && alone > 0.5) return near;
    const { left, top } = stage.getBoundingClientRect();
    const x = (e.clientX - left - (wide - width * scale) / 2) / scale;
    const y = (e.clientY - top - (tall - height * scale) / 2) / scale;
    const gap = ([l, t, w, h]: Area) => Math.hypot(Math.max(l - x, 0, x - l - w), Math.max(t - y, 0, y - t - h));
    return areas.reduce((best, one) => (gap(one.area) < gap(best.area) ? one : best)).id;
  }

  /** Only one object at a time can be close. */
  function zoom(id: ModelId, to: number) {
    move(near && near !== id ? near : id, { zoom: to });
  }

  // Dragging turns an object, and two fingers zoom.
  const fingers = new Map<number, { x: number; y: number }>();
  let travelled = 0;
  let grabbed = $state(false);
  let speed = { turn: 0, tilt: 0, at: 0 };
  const spread = () => {
    const [a, b] = [...fingers.values()];
    return Math.hypot(a.x - b.x, a.y - b.y);
  };

  function down(e: PointerEvent) {
    if (e.button) return;
    stop();
    if (!fingers.size) {
      travelled = 0;
      last = under(e);
    }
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
      if (before > 0) zoom(last, (views[last].zoom * spread()) / before);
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
    move(last, { turn: views[last].turn - dx * 0.0075, tilt: views[last].tilt + dy * 0.006 });
  }

  function up(e: PointerEvent) {
    if (!fingers.delete(e.pointerId) || fingers.size) return;
    grabbed = false;
    if (still || !speed.at || e.type === "pointercancel" || e.timeStamp - speed.at > 60) return;
    // It keeps turning a little, like a heavy thing on a plate.
    let turn = limit(speed.turn, -7, 7);
    let tilt = limit(speed.tilt, -4, 4);
    animate((seconds) => {
      move(last, { turn: views[last].turn + turn * seconds, tilt: views[last].tilt + tilt * seconds });
      const slower = Math.exp(-seconds * 4);
      turn *= slower;
      tilt *= slower;
      return Math.abs(turn) + Math.abs(tilt) > 0.03;
    });
  }

  /** Brings an object to the middle, or puts it back. */
  function toggle(e: MouseEvent) {
    const id = under(e);
    glide({ [id]: { ...views[id], zoom: near === id ? 1 : ALONE } });
  }

  function key(e: KeyboardEvent) {
    const view = views[last];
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
      move(last, by[e.key]);
    } else return;
    e.preventDefault();
  }

  function zoomable(element: HTMLElement) {
    stage = element;
    if (!wheel) return;
    const turn = (e: WheelEvent) => {
      e.preventDefault();
      stop();
      last = under(e);
      zoom(last, views[last].zoom * Math.exp(-limit(e.deltaY, -120, 120) * 0.0016));
    };
    stage.addEventListener("wheel", turn, { passive: false });
    return () => stage.removeEventListener("wheel", turn);
  }

  // ---- Drawing ----

  let renderer = $state.raw<SceneRenderer | null>(null);
  let failed = $state(false);

  function screen(canvas: HTMLCanvasElement) {
    let made: SceneRenderer | null = null;
    const start = () =>
      made
        ?.load()
        .then(() => {
          if (renderer) {
            // After a reset, everything has to be sent again.
            renderer = null;
            queueMicrotask(() => (renderer = made));
            return;
          }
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
      made = new SceneRenderer(canvas);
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
      // Edges are smoothed anyway: more pixels cost memory and nobody can tell.
      const sharp = Math.min(1.5, devicePixelRatio);
      const [w, h] = [Math.round(wide * sharp), Math.round(tall * sharp)];
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      const unit = scale * sharp;
      const [left, top] = [(w - width * unit) / 2, (h - height * unit) / 2];
      const list = placed.filter(({ fade }) => fade > 0);
      renderer.render(list.map((one) => ({ ...one, at: { x: left + one.at.x * unit, y: top + one.at.y * unit, size: one.at.size * unit } })), unit);
    });
  }

  $effect(() => {
    void [placed, wide, tall];
    if (renderer) draw();
  });
  // Still colours cost nothing: the picture stays as it is.
  $effect(() => {
    if (renderer?.paint(rows)) draw();
  });
  for (const kind of ["cooler", "gpu"] as const) {
    $effect(() => {
      const face = faces?.[shownDevice(kind)?.id ?? ""];
      if (renderer?.show(kind, face?.canvas)) draw();
    });
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={["stage", grabbed && "grabbed"]}
  role="group"
  aria-label={t.sceneView}
  tabindex="0"
  bind:clientWidth={wide}
  bind:clientHeight={tall}
  onpointerdown={down}
  onpointermove={drag}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={toggle}
  onkeydown={key}
  {@attach zoomable}
>
  <canvas {@attach screen}></canvas>
  {#if failed}<p>{t.noSceneView}</p>{/if}
  <!-- The same choice exists as real buttons below the drawing -->
  <svg viewBox="0 0 {width} {height}" aria-hidden="true">
    {#each hits as { kind, device, open, fade, d } (kind)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <path
        class={[selected === device.id && "selected"]}
        style:pointer-events={open ? "all" : "none"}
        style:opacity={fade}
        {d}
        onclick={() => travelled < 5 && onselect(selected === device.id ? null : device.id)}
      >
        <title>{label(device)}</title>
      </path>
    {/each}
  </svg>
  {#if moved && renderer}
    <button class="home" title={t.resetView} aria-label={t.resetView} onclick={goHome} onpointerdown={(e) => e.stopPropagation()} ondblclick={(e) => e.stopPropagation()}>
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M4 12a8 8 0 1 0 2.600-5.900 M4 4v4.500h4.500" />
    </svg>
    </button>
  {/if}
</div>

<style>
  .stage {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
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
    /* An object seen from close fades out instead of being cut. */
    mask: linear-gradient(#0000, #000 3% 97%, #0000), linear-gradient(90deg, #0000, #000 3% 97%, #0000);
    mask-composite: intersect;
  }
  .stage > svg {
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
  .stage .home svg {
    position: static;
    width: 18px;
    height: 18px;
  }
  .stage .home path {
    cursor: pointer;
    stroke: currentColor;
    stroke-width: 1.8;
  }
</style>
