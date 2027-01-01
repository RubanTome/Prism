<script lang="ts">
  import { css } from "./color";
  import { glass } from "./glass";
  import { t } from "./i18n";
  import Icon from "./Icon.svelte";
  import { prism } from "./prism.svelte";
  import type { HardwareReport } from "./types";

  let report = $state.raw<HardwareReport | null>(null);
  let message = $state("");

  const hex = (n: number) => n.toString(16).toUpperCase().padStart(4, "0");
  const lit = $derived(prism.devices.filter((d) => !d.simulated));
  const known = $derived((report?.usb ?? []).filter((d) => d.family).sort((a, b) => Number(b.supported) - Number(a.supported)));
  const others = $derived((report?.usb ?? []).filter((d) => !d.family));
  const memoryReady = $derived(report?.memory_access === "ready");
  /** Identical sticks are shown once. */
  const sticks = $derived.by(() => {
    const groups = new Map<string, HardwareReport["memory"][number] & { count: number }>();
    for (const stick of report?.memory ?? []) {
      const key = JSON.stringify(stick);
      groups.set(key, { ...stick, count: (groups.get(key)?.count ?? 0) + 1 });
    }
    return [...groups.values()];
  });

  /** What the lights of a device show now, as a strip. */
  function strip(id: string) {
    const colors = prism.frame[id] ?? [];
    return `linear-gradient(90deg, ${[0, 0.2, 0.4, 0.6, 0.8, 0.99].map((at) => css(colors[Math.floor(at * colors.length)])).join()})`;
  }

  async function scan(detect: boolean) {
    report = null;
    message = "";
    try {
      if (detect) await prism.detect();
      report = await prism.backend.scan();
    } catch (error) {
      report = { motherboard: null, graphics: [], memory: [], memory_access: null, usb: [], drivers: [], conflicts: [], problems: [String(error)] };
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(JSON.stringify({ prism: prism.version, ...report }, null, 2));
      message = t.copied;
    } catch {
      message = t.copyFailed;
    }
  }

  async function enableMemory() {
    message = "";
    try {
      await prism.backend.enableMemory();
    } catch (error) {
      // Windows explains why, usually because the user said no.
      message = String(error);
    }
  }

  void scan(false);
</script>

{#snippet status(ready: boolean, text: string)}
  <span class={["status", ready && "ready"]}>{text}</span>
{/snippet}

<section class="glass" {@attach glass({ blur: 14 })}>
  <header>
    <div>
      <h1>{t.hardware}</h1>
      <p role="status">{message || t.hardwareIntro}</p>
    </div>
    <div class="actions">
      <button onclick={copy} disabled={!report}>{t.copy}</button>
      <button class="primary" onclick={() => scan(true)} disabled={!report}>{t.rescan}</button>
    </div>
  </header>

  {#if report}
    <div class="results">
      {#if report.conflicts.length}
        <div class="notice warning">
          <span class="badge"><Icon name="warning" /></span>
          <div><h3>{report.conflicts.join(", ")}</h3><p>{t.conflicts}. {t.conflictsHint}</p></div>
        </div>
      {/if}
      {#if report.problems.length}
        <div class="notice warning">
          <span class="badge"><Icon name="warning" /></span>
          <div><h3>{t.problems}</h3>{#each report.problems as problem (problem)}<p>{problem}</p>{/each}</div>
        </div>
      {/if}

      <h2>{t.controlled}</h2>
      {#if lit.length}
        <ul class="grid">
          {#each lit as device (device.id)}
            <li class="tile">
              <span class="badge"><Icon name={device.kind} /></span>
              <div>
                <h3>{prism.label(device)}</h3>
                <p>{prism.ledCount(device)} {prism.ledCount(device) > 1 ? t.leds : "LED"}</p>
              </div>
              <i class="strip" style:background={strip(device.id)}></i>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="empty">{t.nothingControlled}</p>
      {/if}

      <h2>{t.inThisPc}</h2>
      <ul class="grid">
        <li class="tile">
          <span class="badge"><Icon name="motherboard" /></span>
          <div><p>{t.motherboard}</p><h3>{report.motherboard ?? t.none}</h3></div>
        </li>
        {#each report.graphics as card, i (i)}
          <li class="tile" title={card.pci_id}>
            <span class="badge"><Icon name="gpu" /></span>
            <div><p>{t.gpu}</p><h3>{card.name}</h3></div>
          </li>
        {/each}
        {#each sticks as stick, i (i)}
          <li class="tile" title={stick.part}>
            <span class="badge"><Icon name="memory" /></span>
            <div>
              <p>{t.memory}</p>
              <h3>{stick.count > 1 ? `${stick.count} × ` : ""}{stick.family ?? (stick.maker || t.unnamed)}</h3>
              {#if stick.supported}{@render status(memoryReady, memoryReady ? t.supported : t.toEnable)}
              {:else if stick.family}{@render status(false, t.unsupported)}{/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if report.memory_access && !memoryReady}
        <div class="notice">
          <span class="badge"><Icon name="memory" /></span>
          <div><h3>{t.enableMemory}</h3><p>{report.memory_access === "driverMissing" ? t.memoryDriver : t.memoryAdmin}</p></div>
          <button class="primary" onclick={enableMemory}>{t.enable}</button>
        </div>
      {/if}

      <h2>{t.usb}</h2>
      <div class="list">
        {#each known as device, i (i)}
          <div class="row">
            <Icon name="other" />
            <h3>{device.family}</h3>
            {@render status(device.supported, device.supported ? t.supported : t.unsupported)}
            <span class="code">{hex(device.vendor_id)}:{hex(device.product_id)}</span>
          </div>
        {/each}
        {#if others.length}
          <details>
            <summary>{t.otherUsb}<span>{others.length}</span></summary>
            {#each others as device, i (i)}
              <p>{device.name || t.unnamed}<span class="code">{hex(device.vendor_id)}:{hex(device.product_id)}</span></p>
            {/each}
          </details>
        {/if}
        {#if !report.usb.length}<p class="row">{t.none}</p>{/if}
        {#if report.drivers.length}
          <details>
            <summary>{t.driverDetails}<span>{report.drivers.length}</span></summary>
            {#each report.drivers as line, i (i)}<p>{line}</p>{/each}
          </details>
        {/if}
      </div>
    </div>
  {:else}
    <p class="empty" role="status">{t.scanning}</p>
  {/if}
</section>

<style>
  section {
    position: fixed;
    inset: 48px 20px 20px 152px;
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 30px 0 0;
    border-radius: 38px;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 30px;
    padding: 0 34px;
  }
  h1 {
    font-size: 25px;
  }
  h2 {
    margin: 14px 0 -2px;
    font-size: 15px;
  }
  h2:first-child {
    margin-top: 0;
  }
  h3 {
    font-size: 14px;
    font-weight: 600;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  p {
    font-size: 13px;
    color: var(--ink-soft);
  }
  header p {
    max-width: 62ch;
    margin-top: 5px;
    font-size: 14px;
  }
  .actions {
    display: flex;
    flex: none;
    gap: 8px;
  }
  button {
    flex: none;
    height: 38px;
    padding: 0 17px;
    border-radius: 19px;
    font-weight: 560;
    background: rgb(255 255 255 / 0.14);
  }
  .primary {
    color: var(--metal);
    background: var(--ink);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 34px 34px;
    user-select: text;
  }
  .results > :global(*) {
    flex: none;
  }
  .results::-webkit-scrollbar {
    width: 6px;
  }
  .results::-webkit-scrollbar-track {
    margin-bottom: 34px;
  }
  .results::-webkit-scrollbar-thumb {
    border-radius: 3px;
    background: rgb(255 255 255 / 0.3);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 10px;
    padding: 0;
    list-style: none;
  }
  .tile,
  .notice,
  .list {
    border-radius: 22px;
    background: rgb(255 255 255 / 0.06);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.07);
  }
  .tile {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 14px;
    padding: 15px;
  }
  .badge {
    display: grid;
    place-items: center;
    flex: none;
    width: 46px;
    height: 46px;
    border-radius: 15px;
    background: rgb(255 255 255 / 0.09);
  }
  .strip {
    grid-column: 1 / -1;
    height: 5px;
    border-radius: 3px;
  }
  .code {
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-soft);
    overflow-wrap: anywhere;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    font-weight: 540;
    color: var(--ink-soft);
  }
  .tile .status {
    margin-top: 3px;
  }
  .status::before {
    content: "";
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #ffb02e;
  }
  .status.ready::before {
    background: #3ddc84;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 15px;
  }
  .notice div {
    flex: 1;
    min-width: 0;
  }
  .notice p {
    max-width: 78ch;
  }
  .warning {
    background: rgb(255 176 46 / 0.12);
    box-shadow: inset 0 0 0 1px rgb(255 176 46 / 0.24);
  }
  .warning .badge {
    color: #ffc562;
    background: rgb(255 176 46 / 0.16);
  }
  .list > * {
    padding: 13px 18px;
  }
  .list > * + * {
    border-top: 1px solid rgb(255 255 255 / 0.08);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 13px;
  }
  .row .code {
    min-width: 76px;
    margin-left: auto;
    text-align: right;
  }
  .row .status {
    margin-left: 4px;
  }
  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 560;
    cursor: pointer;
  }
  summary span {
    color: var(--ink-soft);
  }
  summary::after {
    content: "";
    width: 7px;
    height: 7px;
    margin: -3px 3px 0 auto;
    border: solid var(--ink-soft);
    border-width: 0 2px 2px 0;
    rotate: 45deg;
    transition: rotate 160ms;
  }
  details[open] summary::after {
    rotate: 225deg;
  }
  details p {
    display: flex;
    justify-content: space-between;
    gap: 20px;
    padding-top: 9px;
    overflow-wrap: anywhere;
  }
  .empty {
    color: var(--ink-soft);
  }
  section > .empty {
    padding: 0 34px;
  }
</style>
