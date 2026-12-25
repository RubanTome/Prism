<script lang="ts">
  import { t } from "./i18n";
  import { prism } from "./prism.svelte";

  const home = $derived(prism.home);
  // The fields start from what is saved, then belong to the user.
  let host = $state(prism.home.host);
  let port = $state(prism.home.port);
  let username = $state(prism.home.username);
  /** Null until the user types: the saved one stays. */
  let password = $state<string | null>(null);
  let failed = $state(false);
  let busy = $state(false);

  const edited = $derived(host !== home.host || port !== home.port || username !== home.username || password !== null);
  const message = $derived(
    {
      off: t.homeHint,
      connecting: t.homeConnecting,
      connected: t.homeConnected,
      unreachable: t.homeUnreachable,
      refused: t.homeRefused,
    }[home.status],
  );

  async function save(enabled: boolean) {
    busy = true;
    try {
      await prism.setHome({ enabled, host, port, username, password });
      ({ host, port, username } = prism.home);
      password = null;
      failed = false;
    } catch (error) {
      console.error(error);
      failed = true;
    }
    busy = false;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void save(true);
  }
</script>

<form onsubmit={submit}>
  <div>
    <h2>Home Assistant</h2>
    <p class={["status", home.status]} role="status">{failed ? t.homeSaveFailed : message}</p>
    {#if home.status === "off"}
      <ol>
        {#each t.homeSteps as step (step)}<li>{step}</li>{/each}
      </ol>
    {/if}
  </div>
  <div class="fields">
    <label class="host">{t.homeHost}<input bind:value={host} required placeholder="192.168.1.20" spellcheck="false" autocomplete="off" /></label>
    <label class="port">{t.homePort}<input type="number" bind:value={port} required min="1" max="65535" /></label>
    <label>{t.homeUser}<input bind:value={username} spellcheck="false" autocomplete="off" /></label>
    <label>
      {t.homePassword}
      <input
        type="password"
        value={password ?? ""}
        placeholder={home.has_password ? "••••••••" : ""}
        autocomplete="new-password"
        oninput={(e) => (password = e.currentTarget.value)}
      />
    </label>
    <div class="actions">
      {#if home.enabled}<button type="button" class="quiet" disabled={busy} onclick={() => save(false)}>{t.homeDisconnect}</button>{/if}
      {#if !home.enabled || edited}<button disabled={busy}>{t.homeConnect}</button>{/if}
    </div>
  </div>
</form>

<style>
  form {
    display: grid;
    grid-template-columns: 1fr 300px;
    gap: 30px;
    padding-top: 22px;
    border-top: 1px solid rgb(255 255 255 / 0.12);
  }
  h2 {
    margin-bottom: 8px;
    font-size: 16px;
  }
  .status::before {
    content: "";
    display: inline-block;
    width: 9px;
    height: 9px;
    margin-right: 8px;
    border-radius: 50%;
    background: #ffb02e;
  }
  .status.connected::before {
    background: #3ddc84;
  }
  .status.unreachable::before,
  .status.refused::before {
    background: #ff4d5e;
  }
  .status.off::before {
    display: none;
  }
  ol {
    display: grid;
    gap: 4px;
    margin-top: 8px;
    padding-left: 18px;
    color: var(--ink-soft);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    align-content: start;
    gap: 12px;
  }
  label {
    grid-column: span 3;
    display: grid;
    gap: 5px;
    font-size: 12.5px;
    font-weight: 540;
    color: var(--ink-soft);
  }
  .host {
    grid-column: span 4;
  }
  .port {
    grid-column: span 2;
  }
  input {
    width: 100%;
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: 12px;
    font-size: 14px;
    color: var(--ink);
    background: rgb(10 14 20 / 0.5);
    box-shadow: inset 0 0 0 1px var(--edge);
    user-select: text;
  }
  input::-webkit-inner-spin-button {
    appearance: none;
  }
  .actions {
    grid-column: 1 / -1;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
  button {
    height: 34px;
    padding: 0 16px;
    border-radius: 17px;
    font-weight: 560;
    color: var(--metal);
    background: var(--ink);
  }
  .quiet {
    font-weight: 540;
    color: var(--ink);
    background: rgb(255 255 255 / 0.15);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
