<script module lang="ts">
  // Outlives the component: changing page must not ask again.
  let later = $state(false);
</script>

<script lang="ts">
  import { glass } from "./glass";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import UpdateAction from "./UpdateAction.svelte";

  const { step, version, problem } = $derived(prism.update);
  const busy = $derived(step === "downloading" || step === "installing");
  const message = $derived.by(() => {
    if (busy) return `Prism ${version}`;
    return problem === "install" ? t.installFailed : t.updateQuestion.replace("{version}", version ?? "");
  });
</script>

{#if version && !later}
  <div class="notice glass" role="status" {@attach glass({ bezel: 14, strength: 26, blur: 8 })}>
    <p>{message}</p>
    <UpdateAction />
    {#if !busy}<button onclick={() => (later = true)}>{t.later}</button>{/if}
  </div>
{/if}

<style>
  .notice {
    position: fixed;
    top: 8px;
    left: 144px;
    right: 362px;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 6px;
    width: fit-content;
    margin: 0 auto;
    padding: 6px 6px 6px 18px;
    border-radius: 23px;
    background: linear-gradient(165deg, rgb(38 46 60 / 0.8), rgb(14 18 26 / 0.9));
  }
  p {
    margin-right: 8px;
    font-weight: 540;
    line-height: 1.25;
  }
  .notice > button {
    height: 34px;
    padding: 0 12px;
    border-radius: 17px;
    font-weight: 540;
    white-space: nowrap;
    color: var(--ink-soft);
  }
  .notice > button:hover {
    color: var(--ink);
    background: rgb(255 255 255 / 0.1);
  }
</style>
