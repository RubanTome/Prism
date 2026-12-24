<script lang="ts">
  import { css } from "./color";
  import ColorField from "./ColorField.svelte";
  import { glass } from "./glass";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import type { ColorOrder, Effect, Lighting, Rgb, Source } from "./types";

  const spectrum = "linear-gradient(90deg,#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff)";
  const effects: { id: Effect; swatch: (c: string) => string }[] = [
    { id: "static", swatch: (c) => c },
    { id: "breathing", swatch: (c) => `radial-gradient(circle,${c},transparent 78%)` },
    { id: "wave", swatch: (c) => `linear-gradient(90deg,transparent,${c},transparent,${c},transparent)` },
    { id: "spectrum", swatch: () => spectrum },
    { id: "comet", swatch: (c) => `conic-gradient(from 90deg,transparent 30%,${c})` },
    { id: "stars", swatch: (c) => `radial-gradient(circle at 30% 35%,${c} 9%,transparent 14%),radial-gradient(circle at 68% 28%,${c} 6%,transparent 11%),radial-gradient(circle at 60% 70%,${c} 11%,transparent 16%)` },
    { id: "strobe", swatch: (c) => `repeating-conic-gradient(${c} 0 12.5%,transparent 0 25%)` },
    { id: "cycle", swatch: () => "conic-gradient(#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff,#ff4d5e)" },
    { id: "fire", swatch: () => "linear-gradient(0deg,#ff2a00,#ff7a00 55%,#ffd166)" },
    { id: "musicPulse", swatch: () => "radial-gradient(circle,#fff 12%,#ff4d5e 30%,#9a5cff 62%,transparent 66%)" },
    { id: "musicSpectrum", swatch: () => `linear-gradient(180deg,transparent 45%,#1b2029 45%),${spectrum}` },
    { id: "musicMeter", swatch: () => "linear-gradient(90deg,#3ddc84 45%,#ffb02e 62%,transparent 62%)" },
  ];
  const usual: Partial<Record<Effect, Source>> = {
    cycle: "rainbow",
    spectrum: "rainbow",
    musicPulse: "rainbow",
    musicSpectrum: "rainbow",
  };
  const MAX_PALETTE = 8;
  const MAX_DELAY = 1000;
  const orders: ColorOrder[] = ["rgb", "rbg", "grb", "gbr", "brg", "bgr"];

  const light = $derived(prism.current);
  const device = $derived(prism.devices.find((d) => d.id === prism.selected));
  const delay = $derived(device ? (prism.lighting.delays[device.id] ?? 0) : 0);
  const own = $derived(!!device && device.id in prism.lighting.overrides);
  /** Null stands for the flames, which only fire has. */
  const source = $derived(light.source ?? (light.effect === "fire" ? null : (usual[light.effect] ?? "single")));
  const sources = $derived<(Source | null)[]>([
    ...(light.effect === "fire" ? [null] : []),
    // One plain colour going through itself would not move.
    ...(light.effect === "cycle" || light.effect === "spectrum" ? [] : (["single"] as const)),
    "rainbow",
    "palette",
  ]);

  let edited = $state(0);
  const slot = $derived(Math.min(edited, light.palette.length - 1));
  let name = $state("");

  function setSource(next: Source | null) {
    const palette: Rgb[] = light.palette.length ? light.palette : [light.color, [255, 40, 120]];
    prism.edit(next === "palette" ? { source: next, palette } : { source: next });
  }

  function recolor(color: Rgb) {
    if (source === "palette") prism.edit({ palette: light.palette.map((c, i) => (i === slot ? color : c)) });
    else prism.edit({ color });
  }

  function addColor() {
    prism.edit({ palette: [...light.palette, light.palette[slot]] });
    edited = light.palette.length - 1;
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim()) return;
    prism.saveMode(name.trim());
    name = "";
  }

  const same = (a: Lighting, b: Lighting) =>
    a.effect === b.effect &&
    a.source === b.source &&
    a.brightness === b.brightness &&
    a.speed === b.speed &&
    String(a.color) === String(b.color) &&
    String(a.palette) === String(b.palette);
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
        <input type="radio" name="effect" checked={light.effect === id} onchange={() => prism.edit({ effect: id, source: null })} />
        <span style:background={swatch(css(light.color))}></span>
        {t[id]}
      </label>
    {/each}
  </div>

  {#if light.effect.startsWith("music")}<p class="hint">{t.followsMusic}</p>{/if}

  <div class="sources" role="radiogroup" aria-label={t.source}>
    {#each sources as id (id)}
      <label class={{ active: source === id }}>
        <input type="radio" name="source" checked={source === id} onchange={() => setSource(id)} />
        {id ? t[id] : t.embers}
      </label>
    {/each}
  </div>

  {#if source === "palette"}
    <div class="palette">
      {#each light.palette as color, i (i)}
        <button class={{ active: i === slot }} aria-pressed={i === slot} aria-label="{t.paletteColor} {i + 1}" style:background={css(color)} onclick={() => (edited = i)}></button>
      {/each}
      {#if light.palette.length < MAX_PALETTE}<button class="tool" aria-label={t.addColor} title={t.addColor} onclick={addColor}>+</button>{/if}
      {#if light.palette.length > 1}
        <button class="tool" aria-label={t.removeColor} title={t.removeColor} onclick={() => prism.edit({ palette: light.palette.filter((_, i) => i !== slot) })}>−</button>
      {/if}
    </div>
  {/if}
  {#if source === "single" || source === "palette"}
    <ColorField value={source === "palette" ? light.palette[slot] : light.color} onchange={recolor} />
  {/if}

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

  {#if device?.max_leds}
    <label class="slider">
      <span>{t.ledCount}<output>{prism.ledCount(device)}</output></span>
      <input type="range" min="1" max={device.max_leds} step="1" value={prism.ledCount(device)} style:--fill={(prism.ledCount(device) - 1) / (device.max_leds - 1)} oninput={(e) => prism.setLedCount(device.id, e.currentTarget.valueAsNumber)} />
      <small class="hint">{t.ledCountHint}</small>
    </label>
  {/if}

  {#if device && !device.simulated}
    <label class="slider">
      <span>{t.delay}<output>{delay} ms</output></span>
      <input type="range" min="0" max={MAX_DELAY} step="10" value={delay} style:--fill={delay / MAX_DELAY} oninput={(e) => prism.setDelay(device.id, e.currentTarget.valueAsNumber)} />
      <small class="hint">{t.delayHint}</small>
    </label>
    <label class="order">
      <span>{t.colorOrder}</span>
      <select value={prism.lighting.color_orders[device.id] ?? "rgb"} onchange={(e) => prism.setColorOrder(device.id, e.currentTarget.value as ColorOrder)}>
        {#each orders as order (order)}<option value={order}>{order.toUpperCase()}</option>{/each}
      </select>
      <small class="hint">{t.colorOrderHint}</small>
    </label>
  {/if}

  <section>
    <h2>{t.modes}</h2>
    {#if prism.lighting.modes.length}
      <ul>
        {#each prism.lighting.modes as mode (mode.name)}
          <li class={{ active: same(mode.lighting, light) }}>
            <button onclick={() => prism.edit($state.snapshot(mode.lighting) as Lighting)}>{mode.name}</button>
            <button class="delete" aria-label="{t.deleteMode} {mode.name}" title={t.deleteMode} onclick={() => prism.deleteMode(mode.name)}>×</button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">{t.modesHint}</p>
    {/if}
    <form onsubmit={save}>
      <input bind:value={name} maxlength="40" placeholder={t.modeName} aria-label={t.modeName} />
      <button disabled={!name.trim()}>{t.save}</button>
    </form>
  </section>
</aside>

<style>
  aside {
    position: fixed;
    right: 20px;
    top: 50%;
    translate: 0 calc(-50% + 14px);
    display: flex;
    flex-direction: column;
    gap: 18px;
    width: 332px;
    max-height: calc(100vh - 68px);
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: rgb(255 255 255 / 0.3) transparent;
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
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
    margin: 0 -8px;
  }
  .effects label {
    display: grid;
    justify-items: center;
    gap: 5px;
    padding: 7px 0 6px;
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
  .effects label:has(:focus-visible),
  .sources label:has(:focus-visible) {
    outline: 2px solid var(--ink);
  }
  .effects .active,
  .sources .active,
  li.active {
    color: var(--ink);
    background: rgb(255 255 255 / 0.17);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3);
  }
  .effects input,
  .sources input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .effects span {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.3),
      inset 0 4px 6px rgb(255 255 255 / 0.25);
  }
  .hint {
    font-size: 12.5px;
    color: var(--ink-soft);
  }
  .sources {
    display: flex;
    gap: 4px;
    padding: 4px;
    border-radius: 18px;
    background: rgb(10 14 20 / 0.35);
  }
  .sources label {
    flex: 1;
    padding: 5px 0;
    border-radius: 14px;
    text-align: center;
    font-size: 12.5px;
    font-weight: 540;
    white-space: nowrap;
    color: var(--ink-soft);
    cursor: pointer;
  }
  .palette {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .palette button {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--edge);
  }
  .palette .active {
    box-shadow: 0 0 0 3px #fff;
  }
  .palette .tool {
    line-height: 1;
    font-size: 17px;
    background: rgb(255 255 255 / 0.15);
  }
  section {
    display: grid;
    gap: 10px;
  }
  h2 {
    font-size: 14px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    max-width: 100%;
    border-radius: 16px;
    background: rgb(255 255 255 / 0.08);
  }
  li button {
    height: 32px;
    padding: 0 2px 0 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 540;
  }
  li .delete {
    flex: none;
    padding: 0 11px 0 7px;
    color: var(--ink-soft);
  }
  li .delete:hover {
    color: var(--ink);
  }
  form {
    display: flex;
    gap: 6px;
  }
  form input {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 12px;
    border: 0;
    border-radius: 17px;
    background: rgb(10 14 20 / 0.45);
    box-shadow: inset 0 0 0 1px var(--edge);
    user-select: text;
  }
  form button {
    height: 34px;
    padding: 0 14px;
    border-radius: 17px;
    font-weight: 560;
    color: var(--metal);
    background: var(--ink);
  }
  form button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .order {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 9px;
    font-weight: 540;
  }
  .order small {
    grid-column: 1 / -1;
    font-weight: 450;
  }
  select {
    height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: 17px;
    font: inherit;
    color: inherit;
    background: rgb(10 14 20 / 0.45);
    box-shadow: inset 0 0 0 1px var(--edge);
    cursor: pointer;
  }
  option {
    color: var(--ink);
    background: #1b212c;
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
