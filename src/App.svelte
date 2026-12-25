<script lang="ts">
  import Controls from "./lib/Controls.svelte";
  import { css } from "./lib/color";
  import { glass } from "./lib/glass";
  import Hardware from "./lib/Hardware.svelte";
  import { t } from "./lib/i18n";
  import Icon from "./lib/Icon.svelte";
  import Logo from "./lib/Logo.svelte";
  import { prism } from "./lib/prism.svelte";
  import Rig from "./lib/Rig.svelte";
  import { screens } from "./lib/screens.svelte";
  import Room from "./lib/Room.svelte";
  import Settings from "./lib/Settings.svelte";
  import UpdateNotice from "./lib/UpdateNotice.svelte";

  let view = $state<"lights" | "hardware" | "settings">("lights");

  const swatch = (id: string) => {
    const colors = prism.frame[id] ?? [];
    const stops = [0, 0.33, 0.66].map((at) => css(colors[Math.floor(at * colors.length)]));
    return `linear-gradient(135deg, ${stops.join()})`;
  };
  const demo = $derived(prism.devices.some((d) => d.simulated));

  void prism.start();
</script>

<Room />

<header data-tauri-drag-region>
  <div class="caption">
    <button aria-label={t.minimize} title={t.minimize} onclick={() => prism.backend.window("minimize")}><Icon name="minimize" /></button>
    <button aria-label={t.maximize} title={t.maximize} onclick={() => prism.backend.window("toggleMaximize")}><Icon name="maximize" /></button>
    <button aria-label={t.close} title={t.close} onclick={() => prism.backend.window("close")}><Icon name="close" /></button>
  </div>
</header>

{#if prism.failed}
  <p class="failure" role="alert">{t.startError}</p>
{:else if prism.ready}
  <nav class="glass" {@attach glass({ bezel: 18, strength: 34, blur: 3 })}>
    <p class="brand"><Logo size={27} />Prism</p>
    <button class={{ active: view === "lights" }} aria-current={view === "lights"} onclick={() => (view = "lights")}><Icon name="lights" />{t.lights}</button>
    <button class={{ active: view === "hardware" }} aria-current={view === "hardware"} onclick={() => (view = "hardware")}><Icon name="hardware" />{t.hardware}</button>
    <button class={{ active: view === "settings", news: prism.update.version }} aria-current={view === "settings"} onclick={() => (view = "settings")}><Icon name="settings" />{t.settings}</button>
    <button class={["power", !prism.lighting.power && "off"]} onclick={() => prism.togglePower()}>
      <Icon name="power" />{prism.lighting.power ? t.turnOff : t.turnOn}
    </button>
  </nav>

  {#if view === "lights"}
    <UpdateNotice />
    <main>
      <Rig
        devices={prism.devices}
        frame={prism.frame}
        selected={prism.selected}
        label={(device) => prism.label(device)}
        onselect={(id) => (prism.selected = id)}
        faces={screens.known}
        wheel
      />
      <div class="targets glass" {@attach glass({ bezel: 16, strength: 30, blur: 3 })}>
        <button class={{ active: !prism.selected }} aria-pressed={!prism.selected} onclick={() => (prism.selected = null)}>{t.everything}</button>
        {#each prism.devices as device (device.id)}
          <button
            class={{ active: prism.selected === device.id }}
            aria-pressed={prism.selected === device.id}
            onclick={() => (prism.selected = device.id)}
          >
            <i style:background={swatch(device.id)}></i>{prism.label(device)}
          </button>
        {/each}
      </div>
      {#if demo}<p class="demo">{t.demo}</p>{/if}
    </main>
    <Controls />
  {:else if view === "hardware"}
    <Hardware />
  {:else}
    <Settings />
  {/if}
{/if}

<style>
  header {
    position: fixed;
    inset: 0 0 auto;
    height: 40px;
    z-index: 3;
  }
  .caption {
    position: absolute;
    right: 0;
    display: flex;
  }
  .caption button {
    display: grid;
    place-items: center;
    width: 46px;
    height: 36px;
  }
  .caption button:hover {
    background: rgb(255 255 255 / 0.14);
  }
  .caption button:last-child:hover {
    background: #c42b1c;
  }
  .caption button:focus-visible {
    outline-offset: -3px;
  }
  nav {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 124px;
    padding: 14px 12px;
    border-radius: 0 26px 26px 0;
  }
  .brand {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    margin: 4px 0 26px;
    font-size: 19px;
    font-weight: 680;
    font-stretch: 115%;
    letter-spacing: -0.01em;
  }
  nav button {
    display: grid;
    justify-items: center;
    gap: 5px;
    padding: 12px 2px 10px;
    border-radius: 22px;
    font-size: 12px;
    font-weight: 540;
    color: var(--ink-soft);
  }
  nav button:hover,
  .targets button:hover {
    color: var(--ink);
  }
  nav .active,
  .targets .active {
    color: var(--ink);
    background: rgb(255 255 255 / 0.17);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3);
  }
  /* An update is waiting in the settings. */
  nav .news {
    position: relative;
  }
  nav .news::after {
    content: "";
    position: absolute;
    top: 8px;
    right: 24px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #3d9bff;
  }
  nav .power {
    margin-top: auto;
  }
  nav .off {
    color: var(--metal);
    background: var(--ink);
  }
  main {
    position: fixed;
    inset: 40px 362px 20px 144px;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto auto;
    justify-items: center;
    gap: 14px;
  }
  .targets {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    max-width: 100%;
    padding: 6px;
    border-radius: 25px;
  }
  .targets button {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    padding: 0 10px;
    border-radius: 19px;
    font-weight: 540;
    font-size: 13px;
    white-space: nowrap;
    color: var(--ink-soft);
  }
  .targets i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--edge);
  }
  .demo {
    max-width: 60ch;
    text-align: center;
    font-size: 12.5px;
    color: var(--ink-soft);
  }
  .failure {
    position: fixed;
    inset: 0;
    display: grid;
    place-content: center;
    font-size: 16px;
  }
</style>
