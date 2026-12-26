<script lang="ts">
  import { untrack } from "svelte";
  import { css } from "../lib/color";
  import ColorField from "../lib/ColorField.svelte";
  import { effects } from "../lib/effects";
  import { t } from "../lib/i18n";
  import Icon from "../lib/Icon.svelte";
  import Logo from "../lib/Logo.svelte";
  import Rig from "../lib/Rig.svelte";
  import ScreenPanel from "../lib/ScreenPanel.svelte";
  import type { Frame } from "../lib/types";
  import type { Home } from "./home.svelte";
  import { frequency, sample } from "./simulate";

  const { home }: { home: Home } = $props();
  const FRAME = 50;

  const all = $derived(home.light(null));
  const light = $derived(home.light(home.selected));
  const device = $derived(home.devices.find((d) => d.id === home.selected));
  const lcd = $derived(home.screens.of(device?.id));
  /** The tab of the devices that have both lights and a screen. */
  let tab = $state<"lights" | "screen">("lights");
  const scenes = $derived(home.devices.map((d) => ({ id: d.id, leds: d.zones[0].leds, light: home.light(d.id) })));
  const detached = $derived(scenes.some((s) => s.light.synced === false));
  // Without the details from Prism, syncing may always be useful.
  const canSync = $derived(detached || scenes.some((s) => s.light.synced === null));

  let card: HTMLElement;
  let frame = $state.raw<Frame>({});
  let visible = $state(false);
  const phases = new Map<string, number>();

  function draw(elapsed: number) {
    const next: Frame = {};
    for (const { id, leds, light } of scenes) {
      const phase = ((phases.get(id) ?? 0) + elapsed * frequency(light.lighting)) % 840;
      phases.set(id, phase);
      const lit = home.online && light.on;
      next[id] = Array.from({ length: leds }, (_, i) => (lit ? sample(light.lighting, phase, i / leds) : [0, 0, 0]));
    }
    frame = next;
  }

  $effect(() => {
    const watcher = new IntersectionObserver(([entry]) => (visible = entry.isIntersecting));
    watcher.observe(card);
    return () => watcher.disconnect();
  });
  $effect(() => {
    const resting = !visible;
    // It draws the screens, which must not count as something to follow.
    untrack(() => home.screens.rest(resting));
    return () => home.screens.rest(true);
  });

  // Redrawn when a light changes, then again and again only while something moves.
  $effect(() => {
    if (!visible) return;
    draw(0);
    const moving = home.online && scenes.some(({ light }) => light.on && light.lighting.effect !== "static");
    if (!moving || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let last = performance.now();
    const timer = setInterval(() => {
      const now = performance.now();
      if (!document.hidden) draw(Math.min(0.1, (now - last) / 1000));
      last = now;
    }, FRAME);
    return () => clearInterval(timer);
  });

  const swatch = (id: string) => {
    const colors = frame[id] ?? [];
    return `linear-gradient(135deg, ${[0, 0.33, 0.66].map((at) => css(colors[Math.floor(at * colors.length)])).join()})`;
  };
  const percent = (value: number) => `${Math.round(value * 100)} %`;
</script>

<div class="card" bind:this={card}>
  {#if home.loaded && !home.found}
    <p class="empty">{t.cardMissing}</p>
  {:else if home.found}
    <header>
      <Logo size={26} />
      <h2>{home.title}</h2>
      {#if home.online}
        {#if canSync}<button class="pill" onclick={() => home.sync()}>{t.resync}</button>{/if}
        <button class={["power", all.on && "on"]} aria-pressed={all.on} aria-label={all.on ? t.turnOff : t.turnOn} title={all.on ? t.turnOff : t.turnOn} onclick={() => home.change(null, { on: !all.on })}>
          <Icon name="power" />
        </button>
      {/if}
    </header>

    <div class="body" inert={!home.online}>
      <div class="scene">
        <div class="rig">
          <Rig devices={home.devices} {frame} faces={home.online ? home.screens.known : {}} selected={home.selected} label={home.label} onselect={(id) => (home.selected = id)} />
        </div>
        <div class="targets">
          <button aria-pressed={!home.selected} onclick={() => (home.selected = null)}>{t.everything}</button>
          {#each home.devices as d (d.id)}
            <button aria-pressed={home.selected === d.id} onclick={() => (home.selected = d.id)}>
              <i style:background={swatch(d.id)}></i>{home.label(d)}
            </button>
          {/each}
        </div>
      </div>

      {#if home.online}
        <div class="panel">
          <div class="target">
            <h3>{device ? home.label(device) : t.everything}</h3>
            {#if device}
              <label class="follow">
                {t.deviceOn}
                <input type="checkbox" role="switch" checked={light.on} onchange={(e) => home.change(device.id, { on: e.currentTarget.checked })} />
              </label>
            {/if}
            {#if light.synced === false}<p>{t.own}</p>{/if}
          </div>
          {#if lcd}
            <div class="sources" role="radiogroup" aria-label={device && home.label(device)}>
              {#each ["lights", "screen"] as const as id (id)}
                <label class={{ active: tab === id }}><input type="radio" name="tab" checked={tab === id} onchange={() => (tab = id)} />{t[id]}</label>
              {/each}
            </div>
          {/if}

          {#if lcd && tab === "screen"}
            {#key lcd.info.id}<ScreenPanel status={lcd} screens={home.screens} />{/key}
          {:else}

            <div class="effects" role="group" aria-label={t.effect}>
              {#each effects as { id, bars } (id)}
                <button aria-pressed={!light.mode && light.lighting.effect === id} onclick={() => home.choose(home.selected, id)}>
                  <span>{#each bars as level, i (i)}<i style:height="{2 + level * 16}px" style:opacity={level ? 1 : 0.3}></i>{/each}</span>
                  {t[id]}
                </button>
              {/each}
            </div>

            {#if home.modes.length}
              <div class="modes" role="group" aria-label={t.modes}>
                {#each home.modes as mode (mode)}
                  <button class="pill" aria-pressed={light.mode === mode} onclick={() => home.change(home.selected, { effect: mode })}>{mode}</button>
                {/each}
              </div>
            {/if}

            <ColorField value={light.lighting.color} onchange={(color) => home.change(home.selected, { color })} />

            <label class="slider">
              <span>{t.brightness}<output>{percent(light.lighting.brightness)}</output></span>
              <input type="range" min="0.01" max="1" step="0.01" value={light.lighting.brightness} style:--fill={light.lighting.brightness} oninput={(e) => home.change(home.selected, { brightness: e.currentTarget.valueAsNumber })} />
            </label>
            {#if !device && light.lighting.effect !== "static"}
              <label class="slider">
                <span>{t.speed}<output>{percent(home.speed)}</output></span>
                <input type="range" min="0" max="1" step="0.01" value={home.speed} style:--fill={home.speed} oninput={(e) => home.setSpeed(e.currentTarget.valueAsNumber)} />
              </label>
            {/if}
          {/if}
        </div>
      {:else}
        <p class="empty">{t.cardOffline}</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .card {
    --ink: #f3f6fb;
    --ink-soft: #bcc6d6;
    --metal: #10141b;
    --edge: rgb(255 255 255 / 0.16);
    container-type: inline-size;
    box-sizing: border-box;
    min-height: 120px;
    padding: 18px;
    overflow: hidden;
    border-radius: var(--ha-card-border-radius, 12px);
    color: var(--ink);
    color-scheme: dark;
    background: radial-gradient(circle at 30% 20%, #333c4c, #1b2029 75%);
    font: 450 14px/1.4 var(--ha-font-family-body, Roboto, system-ui, sans-serif);
    user-select: none;
    -webkit-user-select: none;
  }
  .card :global(*) {
    box-sizing: border-box;
  }
  h2,
  h3,
  p {
    margin: 0;
  }
  h2 {
    flex: 1;
    font-size: 20px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  h3 {
    flex: 1;
    font-size: 17px;
    font-weight: 600;
  }
  .card :global(button),
  .card :global(input) {
    font: inherit;
    color: inherit;
  }
  button {
    border: 0;
    background: none;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
  }
  .card :global(:focus-visible) {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-bottom: 14px;
  }
  .power {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.12);
  }
  .power.on {
    color: var(--metal);
    background: var(--ink);
  }
  .pill {
    min-height: 36px;
    padding: 0 14px;
    border-radius: 18px;
    font-weight: 540;
    background: rgb(255 255 255 / 0.12);
  }
  .body {
    display: grid;
    gap: 18px;
  }
  .scene {
    display: grid;
    align-content: start;
    gap: 12px;
    min-width: 0;
  }
  .rig {
    aspect-ratio: 960 / 776;
    max-width: 100%;
  }
  .targets {
    display: flex;
    gap: 6px;
    margin: 0 -18px;
    padding: 2px 18px 6px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .targets button {
    display: flex;
    align-items: center;
    flex: none;
    gap: 7px;
    height: 38px;
    padding: 0 12px;
    border-radius: 19px;
    font-size: 13px;
    font-weight: 540;
    color: var(--ink-soft);
    background: rgb(255 255 255 / 0.06);
  }
  .targets i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--edge);
  }
  [aria-pressed="true"]:not(.power) {
    color: var(--ink) !important;
    background: rgb(255 255 255 / 0.2) !important;
    box-shadow: inset 0 0 0 1.5px rgb(255 255 255 / 0.65);
  }
  .panel :global(.sources label) {
    padding: 8px 0;
  }
  .panel {
    display: grid;
    align-content: start;
    gap: 16px;
    min-width: 0;
  }
  .target {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    min-height: 26px;
  }
  .target p {
    width: 100%;
    font-size: 13px;
    color: var(--ink-soft);
  }
  .effects {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(76px, 1fr));
    gap: 6px;
  }
  .effects button {
    display: grid;
    justify-items: center;
    gap: 5px;
    padding: 9px 2px 7px;
    border-radius: 12px;
    font-size: 11.5px;
    color: var(--ink-soft);
    background: rgb(255 255 255 / 0.06);
  }
  .effects span {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 18px;
  }
  .effects i {
    width: 3px;
    border-radius: 2px;
    background: currentColor;
  }
  .modes {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .empty {
    padding: 14px 0;
    text-align: center;
    color: var(--ink-soft);
  }
  @container (max-width: 519px) {
    header .pill {
      order: 1;
      width: 100%;
    }
  }
  @container (min-width: 760px) {
    .body {
      grid-template-columns: minmax(0, 1fr) 320px;
      gap: 26px;
    }
    .targets {
      flex-wrap: wrap;
      justify-content: center;
    }
  }
</style>
