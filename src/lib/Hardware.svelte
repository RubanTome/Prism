<script lang="ts">
  import { glass } from "./glass";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import type { HardwareReport } from "./types";

  let report = $state.raw<HardwareReport | null>(null);
  let message = $state("");

  const hex = (n: number) => n.toString(16).toUpperCase().padStart(4, "0");
  const usb = $derived(
    [...(report?.usb ?? [])].sort((a, b) => Number(!!b.family) - Number(!!a.family)),
  );

  async function scan() {
    report = null;
    message = "";
    try {
      report = await prism.backend.scan();
    } catch (error) {
      report = { motherboard: null, graphics: [], usb: [], problems: [String(error)] };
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

  void scan();
</script>

<section class="glass" {@attach glass({ blur: 14 })}>
  <header>
    <div>
      <h1>{t.hardwareTitle}</h1>
      <p>{t.hardwareIntro}</p>
    </div>
    <div class="actions">
      <button onclick={scan} disabled={!report}>{t.rescan}</button>
      <button class="primary" onclick={copy} disabled={!report}>{t.copy}</button>
      <p role="status">{message}</p>
    </div>
  </header>

  {#if report}
    <div class="results">
      <h2>{t.motherboard}</h2>
      <p>{report.motherboard ?? t.none}</p>

      <h2>{t.graphics}</h2>
      <ul>
        {#each report.graphics as card (card.pci_id)}<li><span>{card.name}</span><code>{card.pci_id}</code></li>{:else}<li>{t.none}</li>{/each}
      </ul>

      <h2>{t.usb}</h2>
      <ul>
        {#each usb as device, i (i)}
          <li class={{ known: device.family }}>
            <span>{device.name || t.unnamed}{#if device.family}<small>{t.recognized}</small>{/if}</span>
            <code>{hex(device.vendor_id)}:{hex(device.product_id)}</code>
          </li>
        {:else}<li>{t.none}</li>{/each}
      </ul>

      {#if report.problems.length}
        <h2>{t.problems}</h2>
        <ul>{#each report.problems as problem (problem)}<li>{problem}</li>{/each}</ul>
      {/if}
    </div>
  {:else}
    <p role="status">{t.scanning}</p>
  {/if}
</section>

<style>
  section {
    position: fixed;
    inset: 48px 20px 20px 132px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 30px 34px 0;
    border-radius: 38px;
  }
  header {
    display: flex;
    justify-content: space-between;
    gap: 30px;
  }
  header p {
    max-width: 58ch;
    margin-top: 6px;
    color: var(--ink-soft);
  }
  h1 {
    font-size: 25px;
  }
  .actions {
    display: grid;
    grid-template-columns: auto auto;
    align-content: start;
    gap: 8px;
    flex: none;
  }
  .actions button {
    height: 38px;
    padding: 0 16px;
    border-radius: 19px;
    font-weight: 560;
    background: rgb(255 255 255 / 0.15);
  }
  .actions .primary {
    color: var(--metal);
    background: var(--ink);
  }
  .actions button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .actions p {
    grid-column: 1 / -1;
    min-height: 1.45em;
    margin: 0;
    text-align: right;
  }
  .results {
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr);
    gap: 22px 24px;
    align-content: start;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: 30px;
    user-select: text;
  }
  h2 {
    font-size: 14px;
  }
  ul {
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 20px;
    padding-bottom: 9px;
  }
  .known span {
    font-weight: 640;
  }
  small {
    margin-left: 10px;
    padding: 3px 9px;
    border-radius: 10px;
    font-size: 11.5px;
    color: var(--metal);
    background: var(--ink);
  }
  code {
    font: inherit;
    font-variant-numeric: tabular-nums;
    color: var(--ink-soft);
    overflow-wrap: anywhere;
    text-align: right;
  }
</style>
