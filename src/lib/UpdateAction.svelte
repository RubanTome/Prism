<script lang="ts">
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";

  const { step, progress } = $derived(prism.update);
</script>

<!-- The button that installs an update, then what happens after it. -->
{#if step === "available"}
  <button onclick={() => prism.backend.installUpdate()}>{t.installUpdate}</button>
{:else if step === "downloading"}
  <div class="bar" role="progressbar" aria-label={t.downloading} aria-valuenow={progress} aria-valuemin="0" aria-valuemax="100">
    <i style:width="{progress}%"></i><span>{t.downloading} {progress} %</span>
  </div>
{:else if step === "installing"}
  <p role="status">{t.installing}</p>
{/if}

<style>
  button {
    height: 34px;
    padding: 0 16px;
    border-radius: 17px;
    font-weight: 560;
    white-space: nowrap;
    color: var(--metal);
    background: var(--ink);
  }
  .bar {
    position: relative;
    display: grid;
    place-items: center;
    width: 210px;
    height: 34px;
    overflow: hidden;
    border-radius: 17px;
    background: rgb(10 14 20 / 0.6);
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  i {
    position: absolute;
    inset: 0 auto 0 0;
    background: rgb(61 155 255 / 0.55);
    transition: width 160ms;
  }
  span {
    position: relative;
    font-size: 13px;
    font-weight: 540;
    font-variant-numeric: tabular-nums;
  }
</style>
