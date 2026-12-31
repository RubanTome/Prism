<script lang="ts">
  import { HEIGHT, paint, WIDTH } from "./effect-art";
  import { effects, tint } from "./effects";
  import { t } from "./i18n";
  import type { Effect, Frame, Lighting } from "./types";

  interface Props {
    lighting: Lighting;
    /** The effect in use, if it is one of them. */
    chosen: Effect | null;
    /** What the lights show. The chosen scene only moves along with them, so still lights cost nothing. */
    frame: Frame;
    onpick: (effect: Effect) => void;
  }
  const { lighting, chosen, frame, onpick }: Props = $props();

  const PICTURE = 1000 / 30;
  const scale = Math.max(2, Math.ceil(devicePixelRatio));
  const calm = matchMedia("(prefers-reduced-motion: reduce)");

  function scene(canvas: HTMLCanvasElement, id: Effect) {
    const c = canvas.getContext("2d")!;
    const label = canvas.parentElement!;
    let pointed = $state(false);
    const active = $derived(chosen === id);
    // Picking an effect brings its usual colours back. As text, so that the
    // other settings, such as the brightness, redraw nothing.
    const look = $derived(JSON.stringify(active ? [lighting.source, lighting.color, lighting.palette] : [null, lighting.color, []]));
    const colors = $derived.by(() => {
      const [source, color, palette] = JSON.parse(look);
      return (turn: number) => tint({ effect: id, source, color, palette }, turn);
    });
    let time = 0;
    let last = 0;

    function advance(now: number) {
      time += Math.min(0.1, (now - last) / 1000);
      last = now;
      paint(c, id, colors, time);
    }

    /** Calls `draw` at the pace of the lights until it returns false. */
    function play(draw: (now: number) => boolean | void) {
      let drawn = 0;
      let next = requestAnimationFrame(function turn(now) {
        // Displays are never exactly on time.
        if (now - drawn > PICTURE - 4) {
          drawn = now;
          if (draw(now) === false) return;
        }
        next = requestAnimationFrame(turn);
      });
      return () => cancelAnimationFrame(next);
    }

    $effect(() => {
      if (pointed && !calm.matches) {
        last = performance.now();
        return play(advance);
      }
      if (active && id !== "static" && !calm.matches) {
        void frame;
        // One picture out of two is enough at this size, and costs half as much.
        const now = performance.now();
        if (now - last > 45) advance(now);
        return;
      }
      if (!time) return paint(c, id, colors, 0);
      // Melts back into the picture at rest.
      const rest = new OffscreenCanvas(canvas.width, canvas.height);
      paint(rest.getContext("2d")! as unknown as CanvasRenderingContext2D, id, colors, 0);
      let step = 0;
      return play(() => {
        const done = ++step === 8;
        c.globalAlpha = done ? 1 : 0.35;
        c.drawImage(rest, 0, 0);
        c.globalAlpha = 1;
        if (done) time = 0;
        return !done;
      });
    });

    const enter = () => (pointed = true);
    const leave = () => (pointed = false);
    label.addEventListener("pointerenter", enter);
    label.addEventListener("pointerleave", leave);
    return () => {
      label.removeEventListener("pointerenter", enter);
      label.removeEventListener("pointerleave", leave);
    };
  }
</script>

<div class="scenes" role="radiogroup" aria-label={t.effect}>
  {#each effects as id (id)}
    <label class={{ active: chosen === id }}>
      <input type="radio" name="effect" checked={chosen === id} onchange={() => onpick(id)} />
      <canvas width={WIDTH * scale} height={HEIGHT * scale} aria-hidden="true" {@attach (canvas) => scene(canvas, id)}></canvas>
      <span>{t[id]}</span>
    </label>
  {/each}
</div>

<style>
  .scenes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 7px;
  }
  label {
    position: relative;
    overflow: hidden;
    border-radius: 15px;
    background: #090c13;
    cursor: pointer;
  }
  /* Over the picture, so that the light has a clean edge. */
  label::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.13);
    pointer-events: none;
    transition: box-shadow 140ms;
  }
  label:hover::after {
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.42);
  }
  .active::after,
  .active:hover::after {
    box-shadow: inset 0 0 0 2px var(--ink);
  }
  label:has(:focus-visible) {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  canvas {
    display: block;
    width: 100%;
    opacity: 0.84;
    transition: opacity 140ms;
  }
  label:hover canvas,
  .active canvas {
    opacity: 1;
  }
  span {
    position: absolute;
    inset: auto 2px 6px;
    text-align: center;
    font-size: 11.5px;
    font-stretch: 88%;
    font-weight: 580;
    line-height: 1.2;
    color: var(--ink-soft);
  }
  label:hover span,
  .active span {
    color: var(--ink);
  }
  input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
</style>
