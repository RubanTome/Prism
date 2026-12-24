<script lang="ts">
  import { css } from "./color";
  import ColorField from "./ColorField.svelte";
  import { glass } from "./glass";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import type { Effect } from "./types";

  const spectrum = "linear-gradient(90deg,#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff)";
  const effects: { id: Effect; swatch: (c: string) => string }[] = [
    { id: "static", swatch: (c) => c },
    { id: "breathing", swatch: (c) => `radial-gradient(circle,${c},transparent 78%)` },
    { id: "wave", swatch: (c) => `linear-gradient(90deg,transparent,${c},transparent,${c},transparent)` },
    { id: "spectrum", swatch: () => spectrum },
    { id: "cycle", swatch: () => "conic-gradient(#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff,#ff4d5e)" },
  ];

  const light = $derived(prism.current);
  const device = $derived(prism.devices.find((d) => d.id === prism.selected));
  const own = $derived(!!device && device.id in prism.lighting.overrides);
  const usesColor = $derived(light.effect !== "spectrum" && light.effect !== "cycle");
</script>

<aside class="glass" {@attach glass()}>
  <header>
    <h1>{device ? prism.label(device) : t.everything}</h1>
    {#if device}
      <label class="follow">
        <input type="checkbox" role="switch" checked={!own} onchange={(e) => prism.setFollows(device.id, e.currentTarget.checked)} />
        {t.follows}
      </label>
    {:else if prism.overrideCount}
      <button class="resync" onclick={() => prism.resync()}>{t.resync}</button>
    {/if}
  </header>

  <div class="effects" role="radiogroup" aria-label={t.effect}>
    {#each effects as { id, swatch } (id)}
      <label class={{ active: light.effect === id }}>
        <input type="radio" name="effect" checked={light.effect === id} onchange={() => prism.edit({ effect: id })} />
        <span style:background={swatch(css(light.color))}></span>
        {t[id]}
      </label>
    {/each}
  </div>

  {#if usesColor}<ColorField value={light.color} onchange={(color) => prism.edit({ color })} />{/if}

  <label class="slider">
    <span>{t.brightness}<output>{Math.round(light.brightness * 100)} %</output></span>
    <input type="range" min="0" max="1" step="0.01" value={light.brightness} style:--fill={light.brightness} oninput={(e) => prism.edit({ brightness: e.currentTarget.valueAsNumber })} />
  </label>
  {#if light.effect !== "static"}
    <label class="slider">
      <span>{t.speed}<output>{Math.round(light.speed * 100)} %</output></span>
      <input type="range" min="0" max="1" step="0.01" value={light.speed} style:--fill={light.speed} oninput={(e) => prism.edit({ speed: e.currentTarget.valueAsNumber })} />
    </label>
  {/if}
</aside>

<style>
  aside {
    position: fixed;
    right: 20px;
    top: 50%;
    translate: 0 calc(-50% + 14px);
    display: flex;
    flex-direction: column;
    gap: 20px;
    width: 332px;
    max-height: calc(100vh - 68px);
    overflow-y: auto;
    scrollbar-width: none;
    padding: 24px;
    border-radius: 38px;
  }
  header {
    display: grid;
    gap: 10px;
  }
  h1 {
    font-size: 23px;
  }
  .follow {
    display: flex;
    align-items: center;
    gap: 10px;
    cursor: pointer;
  }
  .follow input {
    appearance: none;
    width: 40px;
    height: 24px;
    border-radius: 12px;
    background: rgb(10 14 20 / 0.5);
    box-shadow: inset 0 0 0 1px var(--edge);
    cursor: pointer;
    transition: background 160ms;
  }
  .follow input::before {
    content: "";
    display: block;
    width: 18px;
    height: 18px;
    margin: 3px;
    border-radius: 50%;
    background: var(--ink-soft);
    transition: translate 160ms;
  }
  .follow input:checked {
    background: var(--ink);
  }
  .follow input:checked::before {
    translate: 16px 0;
    background: var(--metal);
  }
  .resync {
    justify-self: start;
    height: 34px;
    padding: 0 14px;
    border-radius: 17px;
    font-weight: 560;
    color: var(--metal);
    background: var(--ink);
  }
  .effects {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 4px;
    margin: 0 -8px;
  }
  .effects label {
    display: grid;
    justify-items: center;
    gap: 7px;
    padding: 8px 0 7px;
    border-radius: 16px;
    font-size: 11px;
    font-stretch: 88%;
    font-weight: 540;
    color: var(--ink-soft);
    cursor: pointer;
  }
  .effects label:hover {
    color: var(--ink);
  }
  .effects label:has(:focus-visible) {
    outline: 2px solid var(--ink);
  }
  .effects .active {
    color: var(--ink);
    background: rgb(255 255 255 / 0.17);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3);
  }
  .effects input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .effects span {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.3),
      inset 0 4px 6px rgb(255 255 255 / 0.25);
  }
  .slider {
    display: grid;
    gap: 9px;
  }
  .slider span {
    display: flex;
    justify-content: space-between;
    font-weight: 540;
  }
  output {
    color: var(--ink-soft);
    font-variant-numeric: tabular-nums;
  }
  .slider input {
    appearance: none;
    width: 100%;
    height: 26px;
    border-radius: 13px;
    cursor: pointer;
    background: linear-gradient(
      90deg,
      rgb(255 255 255 / 0.78) calc(13px + var(--fill) * (100% - 26px)),
      rgb(10 14 20 / 0.45) 0
    );
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  .slider input::-webkit-slider-thumb {
    appearance: none;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 2px 8px rgb(6 9 14 / 0.45);
  }
</style>
