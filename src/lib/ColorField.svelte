<script lang="ts">
  import { css, fromHex, fromHueSaturation, toHex, toHueSaturation } from "./color";
  import { t } from "./i18n";
  import type { Rgb } from "./types";

  let { value, onchange }: { value: Rgb; onchange: (color: Rgb) => void } = $props();

  // Kept apart from the colour: white has no hue, yet the handle must stay in place.
  let picked = $state<{ hue: number; saturation: number } | null>(null);
  const point = $derived.by(() => {
    if (picked && toHex(fromHueSaturation(picked.hue, picked.saturation)) === toHex(value)) return picked;
    return toHueSaturation(value);
  });

  const clamp = (v: number) => Math.min(1, Math.max(0, v));

  function pick(hue: number, saturation: number) {
    // The right edge stops just before 1 so that it does not jump back to the left.
    picked = { hue: Math.min(clamp(hue), 0.999), saturation: clamp(saturation) };
    onchange(fromHueSaturation(picked.hue, picked.saturation));
  }

  function drag(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (event.type === "pointerdown") event.currentTarget.setPointerCapture(event.pointerId);
    else if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const box = event.currentTarget.getBoundingClientRect();
    pick((event.clientX - box.left) / box.width, 1 - (event.clientY - box.top) / box.height);
  }

  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 0.1 : 0.01;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, step],
      ArrowDown: [0, -step],
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    pick(point.hue + move[0], point.saturation + move[1]);
  }

  function type(event: Event & { currentTarget: HTMLInputElement }) {
    const color = fromHex(event.currentTarget.value);
    if (color) onchange(color);
    else event.currentTarget.value = toHex(value);
  }
</script>

<div class="color">
  <div
    class="field"
    role="slider"
    tabindex="0"
    aria-label={t.colorField}
    aria-valuenow={Math.round(point.hue * 360)}
    aria-valuemin="0"
    aria-valuemax="360"
    aria-valuetext={toHex(value)}
    onpointerdown={drag}
    onpointermove={drag}
    onkeydown={key}
  >
    <i style:left="{point.hue * 100}%" style:top="{(1 - point.saturation) * 100}%" style:background={css(value)}></i>
  </div>
  <label>{t.hex}<input value={toHex(value)} maxlength="7" spellcheck="false" onchange={type} /></label>
</div>

<style>
  .color {
    display: grid;
    gap: 12px;
  }
  .field {
    position: relative;
    height: 148px;
    border-radius: 20px;
    cursor: crosshair;
    touch-action: none;
    background:
      linear-gradient(transparent, #fff),
      linear-gradient(90deg, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
    box-shadow: 0 0 0 1px var(--edge);
  }
  i {
    position: absolute;
    width: 26px;
    height: 26px;
    translate: -50% -50%;
    border-radius: 50%;
    border: 3px solid #fff;
    box-shadow: 0 2px 8px rgb(6 9 14 / 0.5);
    pointer-events: none;
  }
  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 540;
  }
  input {
    width: 104px;
    height: 34px;
    border: 0;
    border-radius: 12px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    background: rgb(10 14 20 / 0.45);
    box-shadow: inset 0 0 0 1px var(--edge);
    user-select: text;
  }
</style>
