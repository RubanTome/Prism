<script lang="ts">
  import { css, hueToRgb } from "./color";
  import ColorField from "./ColorField.svelte";
  import { glass } from "./glass";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import type { ColorOrder, Effect, Lighting, Rgb, Source } from "./types";

  // Each effect is drawn as a short LED strip: how high each LED shines, from 0 to 1.
  const strip = (level: (i: number) => number) => Array.from({ length: 9 }, (_, i) => level(i));
  const effects: { id: Effect; bars: number[] }[] = [
    { id: "static", bars: strip(() => 0.62) },
    { id: "breathing", bars: strip((i) => 0.18 + 0.72 * Math.sin(((i + 0.5) / 9) * Math.PI) ** 2) },
    { id: "wave", bars: strip((i) => 0.5 + 0.42 * Math.sin((i / 9) * Math.PI * 4)) },
    { id: "spectrum", bars: strip(() => 0.62) },
    { id: "comet", bars: strip((i) => (i > 7 ? 0 : (i / 7) ** 2)) },
    { id: "stars", bars: [0, 0.55, 0, 0, 0.95, 0, 0.35, 0, 0.7] },
    { id: "strobe", bars: strip((i) => (i % 2 ? 0 : 0.95)) },
    { id: "cycle", bars: strip(() => 0.95) },
    { id: "fire", bars: [0.45, 0.8, 0.55, 1, 0.7, 0.9, 0.5, 0.75, 0.4] },
    { id: "musicPulse", bars: [0, 0.15, 0.4, 0.75, 1, 0.75, 0.4, 0.15, 0] },
    { id: "musicSpectrum", bars: [0.9, 1, 0.65, 0.8, 0.45, 0.6, 0.35, 0.5, 0.2] },
    { id: "musicMeter", bars: strip((i) => (i < 6 ? 0.2 + i * 0.14 : 0)) },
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

  /** Colours of an effect once picked; those being edited for the current one. */
  function barColor(id: Effect, i: number): string {
    const current = id === light.effect;
    const from = current ? source : id === "fire" ? null : (usual[id] ?? "single");
    const colors: Rgb[] =
      from === "rainbow" ? [0, 0.12, 0.35, 0.6, 0.78].map(hueToRgb)
      : from === "palette" ? light.palette
      : from === null ? [[255, 42, 0], [255, 122, 0], [255, 209, 102]]
      : [light.color];
    // The whole device takes one colour after the other, so every LED shows them all.
    if (id === "cycle") return colors.length > 1 ? `linear-gradient(0deg,${colors.map(css).join()})` : css(colors[0]);
    if (from === null) return `linear-gradient(0deg,${colors.map(css).join()})`;
    return from === "rainbow" ? css(hueToRgb(i / 10)) : css(colors[Math.floor((i * colors.length) / 9)]);
  }

  // What the lights really show now: the selected device, or all of them side by side.
  const LIVE = 32;
  const live = $derived.by(() => {
    const shown = device ? [device] : prism.devices;
    if (!shown.length) return "none";
    const stops = Array.from({ length: LIVE }, (_, i) => {
      const at = i / LIVE;
      const colors = prism.frame[shown[Math.floor(at * shown.length)].id] ?? [];
      return `${css(colors[Math.floor(at * colors.length)])} ${(i / LIVE) * 100}% ${((i + 1) / LIVE) * 100}%`;
    });
    return `linear-gradient(90deg,${stops.join()})`;
  });
  /** Colours of the brightness slider. */
  const tint = $derived(
    source === "rainbow" ? "#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff"
    : source === null ? "#ff2a00,#ff7a00,#ffd166"
    : source === "palette" && light.palette.length > 1 ? light.palette.map(css).join()
    : `${css(light.palette.length && source === "palette" ? light.palette[0] : light.color)},#fff`,
  );
  const modeColors = ({ effect, source: own, palette, color }: Lighting) => {
    const from = own ?? (effect === "fire" ? null : (usual[effect] ?? "single"));
    if (from === "rainbow") return "conic-gradient(#ff4d5e,#ffb02e,#3ddc84,#3d9bff,#9a5cff,#ff4d5e)";
    if (from === null) return "linear-gradient(0deg,#ff2a00,#ffd166)";
    return from === "palette" && palette.length > 1 ? `linear-gradient(135deg,${palette.map(css).join()})` : css(palette.length && from === "palette" ? palette[0] : color);
  };

  let settingsOpen = $state(false);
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
    <div class="live" style:--live={live} aria-hidden="true"></div>
    {#if device}
      <label class="follow">
        <input type="checkbox" role="switch" checked={!prism.lighting.off.includes(device.id)} onchange={(e) => prism.setOff(device.id, !e.currentTarget.checked)} />
        {t.deviceOn}
      </label>
      <label class="follow">
        <input type="checkbox" role="switch" checked={!own} onchange={(e) => prism.setFollows(device.id, e.currentTarget.checked)} />
        {t.follows}
      </label>
    {:else if prism.overrideCount}
      <button class="resync" onclick={() => prism.resync()}>{t.resync}</button>
    {/if}
  </header>

  <div class="effects" role="radiogroup" aria-label={t.effect}>
    {#each effects as { id, bars } (id)}
      <label class={{ active: light.effect === id }}>
        <input type="radio" name="effect" checked={light.effect === id} onchange={() => prism.edit({ effect: id, source: null })} />
        <span>{#each bars as level, i (i)}<i style:height="{3 + level * 23}px" style:opacity={level ? 1 : 0.25} style:background={level ? barColor(id, i) : "#fff"}></i>{/each}</span>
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

  <label class="slider" style:--tint={tint}>
    <span>{t.brightness}<output>{Math.round(light.brightness * 100)} %</output></span>
    <input type="range" min="0" max="1" step="0.01" value={light.brightness} style:--fill={light.brightness} oninput={(e) => prism.edit({ brightness: e.currentTarget.valueAsNumber })} />
  </label>
  {#if light.effect !== "static"}
    <label class="slider">
      <span>{t.speed}<output>{Math.round(light.speed * 100)} %</output></span>
      <input type="range" min="0" max="1" step="0.01" value={light.speed} style:--fill={light.speed} oninput={(e) => prism.edit({ speed: e.currentTarget.valueAsNumber })} />
    </label>
  {/if}

  {#if device && (device.max_leds || !device.simulated)}
    <details bind:open={settingsOpen}>
      <summary>{t.deviceSettings}</summary>
      {#if device.max_leds}
        <label class="slider">
          <span>{t.ledCount}<output>{prism.ledCount(device)}</output></span>
          <input type="range" min="1" max={device.max_leds} step="1" value={prism.ledCount(device)} style:--fill={(prism.ledCount(device) - 1) / (device.max_leds - 1)} oninput={(e) => prism.setLedCount(device.id, e.currentTarget.valueAsNumber)} />
          <small class="hint">{t.ledCountHint}</small>
        </label>
      {/if}

      {#if !device.simulated}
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
    </details>
  {/if}

  <section>
    <h2>{t.modes}</h2>
    {#if prism.lighting.modes.length}
      <ul>
        {#each prism.lighting.modes as mode (mode.name)}
          <li class={{ active: same(mode.lighting, light) }}>
            <button onclick={() => prism.edit($state.snapshot(mode.lighting) as Lighting)}><i style:background={modeColors(mode.lighting)}></i><span>{mode.name}</span></button>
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
    gap: 17px;
    width: 332px;
    max-height: calc(100vh - 68px);
    overflow-y: auto;
    padding: 22px;
    border-radius: 34px;
    /* Darker than the other slabs: text must stay clear over the rays. */
    background: linear-gradient(165deg, rgb(38 46 60 / 0.66), rgb(14 18 26 / 0.84) 45%);
  }
  aside::-webkit-scrollbar {
    width: 6px;
  }
  /* Kept clear of the round corners. */
  aside::-webkit-scrollbar-track {
    margin: 30px 0;
  }
  aside::-webkit-scrollbar-thumb {
    border-radius: 3px;
    background: rgb(255 255 255 / 0.3);
  }
  aside > :global(*) {
    flex: none;
  }
  header {
    display: grid;
    gap: 12px;
  }
  .live {
    position: relative;
    height: 12px;
  }
  .live::before,
  .live::after {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--live);
  }
  .live::before {
    inset: 2px 0;
    filter: blur(9px);
    opacity: 0.75;
  }
  /* One block per LED. */
  .live::after {
    border-radius: 4px;
    mask: linear-gradient(90deg, #000 calc(100% - 2px), transparent 0) 0 0 / calc(100% / 32) 100%;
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
    gap: 6px;
  }
  .effects label {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 9px 0 7px;
    border-radius: 14px;
    background: rgb(255 255 255 / 0.05);
    font-size: 11px;
    font-stretch: 86%;
    font-weight: 540;
    color: var(--ink-soft);
    cursor: pointer;
    transition: background 140ms;
  }
  .effects label:hover {
    color: var(--ink);
    background: rgb(255 255 255 / 0.1);
  }
  .effects label:has(:focus-visible),
  .sources label:has(:focus-visible) {
    outline: 2px solid var(--ink);
  }
  .effects label.active {
    color: var(--ink);
    background: rgb(4 6 10 / 0.6);
    box-shadow: 0 0 0 2px var(--ink);
  }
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
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    height: 26px;
  }
  .effects i {
    width: 4px;
    border-radius: 2px;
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
  section,
  details {
    padding-top: 15px;
    border-top: 1px solid rgb(255 255 255 / 0.12);
  }
  section {
    display: grid;
    gap: 10px;
  }
  summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 640;
    font-stretch: 118%;
    cursor: pointer;
  }
  summary::after {
    content: "";
    width: 7px;
    height: 7px;
    margin-right: 4px;
    border: solid var(--ink-soft);
    border-width: 0 2px 2px 0;
    rotate: 45deg;
    transition: rotate 160ms;
  }
  details[open] summary::after {
    rotate: 225deg;
  }
  details > label {
    margin-top: 16px;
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
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 32px;
    padding: 0 2px 0 10px;
    white-space: nowrap;
    font-weight: 540;
  }
  li span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  li i {
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--edge);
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
    gap: 5px;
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
    display: block;
    width: 100%;
    height: 24px;
    border-radius: 12px;
    background: none;
    cursor: pointer;
  }
  .slider input::-webkit-slider-runnable-track {
    height: 10px;
    border-radius: 5px;
    background:
      linear-gradient(90deg, transparent calc(12px + var(--fill) * (100% - 24px)), #10151e 0),
      linear-gradient(90deg, var(--tint, #8d9ab0, #f3f6fb));
    box-shadow: 0 0 0 1px var(--edge);
  }
  .slider input::-webkit-slider-thumb {
    appearance: none;
    width: 24px;
    height: 24px;
    margin-top: -7px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 2px 8px rgb(6 9 14 / 0.55);
  }
</style>
