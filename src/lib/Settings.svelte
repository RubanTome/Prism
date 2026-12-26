<script lang="ts">
  import { glass } from "./glass";
  import HomeAssistant from "./HomeAssistant.svelte";
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";
  import UpdateAction from "./UpdateAction.svelte";

  let startup = $state(false);
  let startupFailed = $state(false);
  // Asked each time: the Task Manager can change it too.
  void prism.backend.startup().then((on) => (startup = on));
  async function setStartup(on: boolean) {
    startup = on;
    startupFailed = await prism.backend.setStartup(on).then(() => false, () => true);
    startup = await prism.backend.startup();
  }

  const { step, version, problem } = $derived(prism.update);
  const message = $derived.by(() => {
    if (problem === "check") return t.checkFailed;
    if (problem === "install") return t.installFailed;
    if (step === "checking") return t.checking;
    if (version) return t.updateReady.replace("{version}", version);
    return step === "upToDate" ? t.upToDate : t.updatesHint;
  });
</script>

<section class="glass" {@attach glass({ blur: 14 })}>
  <h1>{t.settings}</h1>
  <label class="row start">
    <span>
      <b>{t.startup}</b>
      <span class="soft" role="status">{startupFailed ? t.startupFailed : t.startupHint}</span>
    </span>
    <span class="follow"><input type="checkbox" role="switch" checked={startup} onchange={(e) => setStartup(e.currentTarget.checked)} /></span>
  </label>
  <div class="row">
    <div>
      <h2>{t.updates}</h2>
      <p>{t.installedVersion} {prism.version}</p>
      <p class="soft" role="status">{message}</p>
      {#if version}<p class="soft">{t.updateSteps}</p>{/if}
    </div>
    <div class="actions">
      <UpdateAction />
      {#if step !== "downloading" && step !== "installing"}
        <button class="check" disabled={step === "checking"} onclick={() => prism.backend.checkUpdate()}>{t.checkUpdates}</button>
      {/if}
    </div>
  </div>
  <HomeAssistant />
</section>

<style>
  section {
    position: fixed;
    inset: 48px 20px auto 152px;
    display: grid;
    gap: 24px;
    max-width: 780px;
    max-height: calc(100vh - 68px);
    overflow-y: auto;
    padding: 30px 34px 34px;
    border-radius: 38px;
  }
  h1 {
    font-size: 25px;
  }
  h2 {
    margin-bottom: 8px;
    font-size: 16px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 30px;
    padding-top: 22px;
    border-top: 1px solid rgb(255 255 255 / 0.12);
  }
  .start {
    align-items: center;
    cursor: pointer;
  }
  .start b {
    display: block;
    font-size: 16px;
    font-weight: 640;
    font-stretch: 118%;
  }
  .start .soft {
    display: block;
  }
  .soft {
    max-width: 52ch;
    margin-top: 4px;
    color: var(--ink-soft);
  }
  .actions {
    display: grid;
    justify-items: end;
    align-content: start;
    gap: 8px;
    flex: none;
  }
  .check {
    height: 34px;
    padding: 0 16px;
    border-radius: 17px;
    font-weight: 540;
    background: rgb(255 255 255 / 0.15);
  }
  .check:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
