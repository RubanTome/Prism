<script lang="ts">
  import { css } from "./color";
  import { effects, tint } from "./effects";
  import { t } from "./i18n";
  import type { Effect, Lighting, Rgb } from "./types";

  interface Props {
    lighting: Lighting;
    /** The effect in use, if it is one of them. */
    chosen: Effect | null;
    onpick: (effect: Effect) => void;
  }
  const { lighting, chosen, onpick }: Props = $props();
  const id = $props.id();

  /** On a grid of 24: what is drawn with a line, the same but fainter, and what is filled. */
  const icons: Record<Effect, { line?: string; soft?: string; fill?: string }> = {
    static: { fill: "M12 4.500a7.500 7.500 0 1 0 0 15a7.500 7.500 0 1 0 0-15Z" },
    breathing: { fill: "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6Z", line: "M12 5.500a6.500 6.500 0 1 0 0 13a6.500 6.500 0 1 0 0-13Z", soft: "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20Z" },
    wave: { line: "M2 9.500c2.500-4.500 5-4.500 7.500 0s5 4.500 7.500 0c1.600-2.900 3.300-4 5-3.200", soft: "M2 16.500c2.500-4.500 5-4.500 7.500 0s5 4.500 7.500 0c1.600-2.900 3.300-4 5-3.200" },
    spectrum: { line: "M2 17.500a10 10 0 0 1 20 0 M5.800 17.500a6.200 6.200 0 0 1 12.400 0 M9.600 17.500a2.400 2.400 0 0 1 4.800 0" },
    comet: { fill: "M16.500 3.500a4 4 0 1 0 0 8a4 4 0 1 0 0-8Z", line: "M11 13 3.500 20.500", soft: "M9.500 8.500 4 14 M15.500 14.500 10 20" },
    stars: { line: "M19.500 14.800A8.300 8.300 0 1 1 10 4a6.600 6.600 0 0 0 9.500 10.800Z", fill: "M17.500 2.500c.4 2.300 1.200 3.100 3.500 3.500c-2.300.4-3.100 1.200-3.500 3.500c-.4-2.300-1.200-3.100-3.500-3.500c2.300-.4 3.100-1.200 3.500-3.500Z" },
    strobe: { line: "M13.500 2.500 4.500 13.500H11L10.500 21.500 19.500 10.500H13Z" },
    cycle: { line: "M4 10.500A8.200 8.200 0 0 1 19 7.500 M19.500 3.500v4.500H15 M20 13.500A8.200 8.200 0 0 1 5 16.500 M4.500 20.500V16H9" },
    fire: { line: "M12 2.500c.6 3.700 6.500 6 6.500 12a6.500 6.500 0 0 1-13 0c0-2.300 1-4 2.300-5.300c.3 1.700 1 2.600 2.200 3c-.5-3.600.2-7 2-9.700Z" },
    musicPulse: { line: "M2 12h4L9 4.500 15 19.500 18 12h4" },
    musicSpectrum: { line: "M4 10v4 M8 6v12 M12 9v6 M16 4v16 M20 9.500v5" },
    musicMeter: { line: "M3.500 9.500v5H7L12 19V5L7 9.500Z M15.500 9a4.200 4.200 0 0 1 0 6", soft: "M18.300 6a8.400 8.400 0 0 1 0 12" },
  };

  /** Lifts colours that are too dark to be seen. */
  function visible(color: Rgb): Rgb {
    const max = Math.max(...color);
    return max >= 120 ? color : max < 8 ? [150, 158, 172] : (color.map((v) => Math.round((v * 120) / max)) as Rgb);
  }
  const colors = $derived(chosen ? [0, 0.2, 0.4, 0.6, 0.8].map((turn) => css(visible(tint({ ...lighting, effect: chosen }, turn)))) : []);
</script>

<!-- The colours of the chosen effect, for its icon. -->
<svg class="colors" aria-hidden="true">
  <linearGradient {id} gradientUnits="userSpaceOnUse" x1="3" y1="21" x2="21" y2="3">
    {#each colors as color, i (i)}<stop offset={i / 4} stop-color={color} />{/each}
  </linearGradient>
</svg>

<div class="effects" role="radiogroup" aria-label={t.effect}>
  {#each effects as effect (effect)}
    <label class={{ active: chosen === effect }} style:--paint={chosen === effect ? `url(#${id})` : "currentColor"}>
      <input type="radio" name="effect" checked={chosen === effect} onchange={() => onpick(effect)} />
      <svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true">
        {#if icons[effect].soft}<path class="soft" d={icons[effect].soft} />{/if}
        {#if icons[effect].line}<path d={icons[effect].line} />{/if}
        {#if icons[effect].fill}<path class="fill" d={icons[effect].fill} />{/if}
      </svg>
      {t[effect]}
    </label>
  {/each}
</div>

<style>
  .colors {
    position: absolute;
    width: 0;
    height: 0;
  }
  .effects {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  label {
    display: grid;
    justify-items: center;
    gap: 8px;
    padding: 13px 0 10px;
    border-radius: 16px;
    font-size: 11.5px;
    font-stretch: 86%;
    font-weight: 540;
    line-height: 1.2;
    white-space: nowrap;
    color: var(--ink-soft);
    background: rgb(255 255 255 / 0.05);
    cursor: pointer;
    transition:
      color 140ms,
      background 140ms;
  }
  label:hover {
    color: var(--ink);
    background: rgb(255 255 255 / 0.1);
  }
  label.active {
    color: var(--ink);
    background: rgb(4 6 10 / 0.55);
    box-shadow: inset 0 0 0 1.5px rgb(255 255 255 / 0.85);
  }
  label:has(:focus-visible) {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  path {
    fill: none;
    stroke: var(--paint);
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .soft {
    opacity: 0.45;
  }
  .fill {
    fill: var(--paint);
    stroke: none;
  }
</style>
