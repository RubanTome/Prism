<script lang="ts">
  import { fromHex, toHex } from "./color";
  import ColorField from "./ColorField.svelte";
  import { language, t } from "./i18n";
  import { atOnce, compose, drawOver, fonts, Pictures, readingName, shownReadings, toPixels, type Draft } from "./screen-art";
  import type { Screens } from "./screens.svelte";
  import type { Reading, Rgb, ScreenContent, ScreenStatus } from "./types";

  const { status, screens }: { status: ScreenStatus; screens: Screens } = $props();

  const MAX_ZOOM = 4;
  /** An animation starts with few images: each one takes many seconds to send. */
  const USUAL_FRAMES = 12;
  const names: Record<ScreenContent, string> = { readings: t.showReadings, picture: t.showPicture, mascot: t.showMascot, cycle: t.showCycle };
  const about: Record<ScreenContent, string> = { readings: t.aboutReadings, picture: t.aboutPicture, mascot: t.aboutMascot, cycle: t.aboutCycle };

  const info = $derived(status.info);
  const shown = $derived(status.state);
  const known = $derived(info.looks[shown.look] ?? []);
  const uses = (content: ScreenContent) => shown.content === content || (shown.content === "cycle" && shown.cycle.includes(content));
  const over = $derived(info.readings_on_picture && shown.over_picture && uses("picture"));
  const changing = $derived(shown.content === "cycle" || ((shown.content === "readings" || over) && !atOnce(status) && shownReadings(status).length > 1));

  const changed = <T,>(list: T[], one: T, wanted: boolean) => (wanted ? [...list.filter((v) => v !== one), one] : list.filter((v) => v !== one));
  function toggleReading(reading: Reading, wanted: boolean) {
    let readings = changed(shown.readings, reading, wanted);
    // The first looks of the cooler have one place for both.
    const other = ({ temperature: "clock", clock: "temperature" } as Partial<Record<Reading, Reading>>)[reading];
    if (wanted && other && atOnce(status)) readings = changed(readings, other, false);
    screens.edit(info.id, { readings });
  }
  function toggleCycle(content: ScreenContent, wanted: boolean) {
    // Always in the same order, and never empty
    const next = info.contents.filter((c) => c !== "cycle" && (c === content ? wanted : shown.cycle.includes(c)));
    if (next.length) screens.edit(info.id, { cycle: next });
  }

  // ---- The picture being prepared ----

  const blank: Draft = { zoom: 1, x: 0, y: 0, text: "", textColor: [255, 255, 255], font: fonts[0], textSize: 0.2, textPlace: [0.5, 0.5], back: [0, 0, 0] };
  let draft = $state<Draft>({ ...blank });
  let editing = $state(false);
  let pictures = $state.raw<Pictures | null>(null);
  let first = $state.raw<ImageBitmap | null>(null);
  let frames = $state(1);
  let turn = $state(0);
  let bad = $state(false);
  let busy = $state(false);
  let picking = $state(false);

  const animated = $derived(frames > 1);
  const most = $derived(Math.min(pictures?.count ?? 1, info.max_frames));
  const seconds = $derived(animated ? info.times.animation + info.times.frame * frames : info.times.picture);
  const time = $derived(
    new Intl.NumberFormat(language, { style: "unit", unit: seconds < 90 ? "second" : "minute", unitDisplay: "long" }).format(seconds < 90 ? seconds : Math.ceil(seconds / 60)),
  );

  function edit() {
    draft = { ...blank };
    turn = shown.turn;
    editing = true;
  }

  function leave() {
    pictures?.close();
    first?.close();
    [pictures, first, frames, editing, bad] = [null, null, 1, false, false];
  }
  $effect(() => leave);

  async function choose() {
    if (picking) return;
    picking = true;
    try {
      const file = await screens.pick();
      if (!file.byteLength) return;
      if (!editing) edit();
      const next = await Pictures.open(file);
      const small = new OffscreenCanvas(...fit(next.size));
      await next.use(0, (image) => small.getContext("2d")!.drawImage(image, 0, 0, small.width, small.height));
      const bitmap = small.transferToImageBitmap();
      pictures?.close();
      first?.close();
      [pictures, first, bad] = [next, bitmap, false];
      frames = Math.min(next.count, info.max_frames, USUAL_FRAMES);
      draft = { ...draft, zoom: 1, x: 0, y: 0 };
    } catch (error) {
      console.error(error);
      if (!editing) edit();
      bad = true;
    } finally {
      picking = false;
    }
  }

  /** Large photos are made smaller while they are prepared. */
  function fit([w, h]: [number, number]): [number, number] {
    const part = Math.min(1, 1600 / Math.max(w, h));
    return [Math.max(1, Math.round(w * part)), Math.max(1, Math.round(h * part))];
  }

  /** Keeps the screen covered. */
  function moved(next: Draft): Draft {
    if (!pictures) return next;
    const [w, h] = pictures.size;
    const scale = Math.max(info.width / w, info.height / h) * next.zoom;
    const [x, y] = [(w * scale - info.width) / 2, (h * scale - info.height) / 2];
    return { ...next, x: Math.min(x, Math.max(-x, next.x)), y: Math.min(y, Math.max(-y, next.y)) };
  }

  const inside = (value: number, most: number) => Math.min(most, Math.max(0, value));

  /** Where the readings are over the picture. Only whole pixels are kept. */
  const room = $derived(info.readings_on_picture ?? [1, 1]);
  function put(place: [number, number]) {
    screens.edit(info.id, { place: [Math.round(inside(place[0], room[0])), Math.round(inside(place[1], room[1]))] });
  }

  /** Size of the text in the preview, and what the pointer holds, from where it was. */
  let textBox: [number, number] = [0, 0];
  let held: { what: "text" | "picture" | "readings"; from: [number, number]; x: number; y: number } | null = null;
  const movable = $derived(editing ? !!pictures || !!draft.text.trim() : over && shown.on);

  function drag(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (!movable) return;
    const part = info.width / event.currentTarget.clientWidth;
    const [x, y] = [event.offsetX * part, event.offsetY * part];
    if (event.type === "pointerdown") {
      event.currentTarget.setPointerCapture(event.pointerId);
      const [middle, line] = [draft.textPlace[0] * info.width, draft.textPlace[1] * info.height];
      const onText = Math.abs(x - middle) <= textBox[0] / 2 && Math.abs(y - line) <= textBox[1] / 2;
      if (!editing) held = { what: "readings", from: [...shown.place], x, y };
      else if (textBox[0] && (onText || !pictures)) held = { what: "text", from: [...draft.textPlace], x, y };
      else held = { what: "picture", from: [draft.x, draft.y], x, y };
      return;
    }
    if (!held || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const [right, down] = [x - held.x, y - held.y];
    const [a, b] = held.from;
    if (held.what === "readings") put([a + right, b + down]);
    else if (held.what === "text") draft = { ...draft, textPlace: [inside(a + right / info.width, 1), inside(b + down / info.height, 1)] };
    else draft = moved({ ...draft, x: a + right, y: b + down });
  }

  function preview(canvas: HTMLCanvasElement) {
    const pen = canvas.getContext("2d")!;
    $effect(() => {
      if (editing) {
        textBox = compose(pen, info, draft, first, pictures?.size ?? [1, 1]);
        // Shows where the values will be, to place the picture around them.
        const [reading] = shownReadings(status);
        if (info.readings_on_picture && shown.over_picture && reading) drawOver(pen, status, reading);
        return;
      }
      const face = screens.faces[info.id];
      if (face) pen.drawImage(face.canvas, 0, 0);
    });
  }

  async function send() {
    busy = true;
    try {
      const canvas = new OffscreenCanvas(info.width, info.height);
      const pen = canvas.getContext("2d", { willReadFrequently: true })!;
      const size = info.width * info.height * 2;
      const pixels = new Uint8Array(size * frames);
      const source = pictures;
      for (let i = 0; i < frames; i++) {
        // Spread over the whole animation when some are left out
        if (source) await source.use(Math.floor((i * source.count) / frames), (image) => compose(pen, info, draft, image, source.size));
        else compose(pen, info, draft, null, [1, 1]);
        toPixels(pen, info, pixels, i * size);
      }
      const delay = source ? (source.delay * source.count) / frames : 0;
      await screens.send(info.id, Math.round(Math.min(60_000, delay)), turn, pixels);
      leave();
    } catch (error) {
      console.error(error);
      bad = true;
    }
    busy = false;
  }

  const color = (value: string, then: (c: Rgb) => void) => {
    const next = fromHex(value);
    if (next) then(next);
  };
</script>

{#snippet slider(name: string, text: string, value: number, low: number, high: number, step: number, change: (value: number) => void)}
  <label class="slider">
    <span>{name}<output>{text}</output></span>
    <input type="range" min={low} max={high} {step} {value} style:--fill={(value - low) / (high - low || 1)} oninput={(e) => change(e.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

<canvas
  class={{ round: info.round, movable }}
  width={info.width}
  height={info.height}
  aria-hidden="true"
  onpointerdown={drag}
  onpointermove={drag}
  {@attach preview}
></canvas>

{#if status.progress !== null}
  <div class="sending">
    <span>{t.sendingPicture}<output>{Math.floor(status.progress * 100)} %</output></span>
    <progress value={status.progress} aria-label={t.sendingPicture}></progress>
    {#if screens.sends}<button class="button quiet" onclick={() => screens.forget(info.id)}>{t.cancel}</button>{/if}
  </div>
{:else if status.error}
  <div class="sending" role="alert">
    <p>{status.error.startsWith("upload") ? t.sendFailed : t.screenFailed}</p>
    {#if screens.sends}<button class="button" onclick={() => screens.retry(info.id)}>{t.sendAgain}</button>{/if}
  </div>
{/if}

{#if editing}
  {#if bad}<p class="hint" role="alert">{t.badPicture}</p>{/if}
  {#if pictures}
    <p class="hint">{t.dragPicture}{#if pictures.count > 1 && info.max_frames === 1}<br />{t.stillPicture}{/if}</p>
    {@render slider(t.pictureSize, `${Math.round(draft.zoom * 100)} %`, draft.zoom, 1, MAX_ZOOM, 0.01, (zoom) => {
      const part = zoom / draft.zoom;
      draft = moved({ ...draft, zoom, x: draft.x * part, y: draft.y * part });
    })}
    {#if most > 1}{@render slider(t.frames, String(frames), frames, 1, most, 1, (v) => (frames = v))}{/if}
  {/if}
  <textarea rows="2" maxlength="80" placeholder={t.pictureText} aria-label={t.pictureText} bind:value={draft.text}></textarea>
  {#if draft.text.trim()}
    {@render slider(t.textSize, `${Math.round(draft.textSize * 100)} %`, draft.textSize, 0.08, 0.6, 0.01, (v) => (draft.textSize = v))}
    {@render slider(t.placeAcross, `${Math.round(draft.textPlace[0] * 100)} %`, draft.textPlace[0], 0, 1, 0.01, (v) => (draft.textPlace[0] = v))}
    {@render slider(t.placeDown, `${Math.round(draft.textPlace[1] * 100)} %`, draft.textPlace[1], 0, 1, 0.01, (v) => (draft.textPlace[1] = v))}
    <label class="pick">
      {t.font}
      <select bind:value={draft.font}>
        {#each fonts as font (font)}<option value={font} style:font-family={font}>{font.replace(" Variable", "")}</option>{/each}
      </select>
    </label>
    <label class="pick">{t.textColor}<input type="color" value={toHex(draft.textColor)} oninput={(e) => color(e.currentTarget.value, (c) => (draft.textColor = c))} /></label>
  {/if}
  <details>
    <summary>{t.moreOptions}</summary>
    <label class="pick">{t.backColor}<input type="color" value={toHex(draft.back)} oninput={(e) => color(e.currentTarget.value, (c) => (draft.back = c))} /></label>
    <label class="pick">
      {t.turned}
      <select value={turn} onchange={(e) => (turn = Number(e.currentTarget.value))}>
        {#each info.turns as quarter (quarter)}<option value={quarter}>{quarter * 90}°</option>{/each}
      </select>
    </label>
  </details>
  <div class="row">
    {#if pictures || draft.text.trim()}<button class="button" disabled={busy} onclick={send}>{t.send}</button>{/if}
    <button class="button quiet" disabled={picking} onclick={choose}>{pictures ? t.otherPicture : t.choosePicture}</button>
    <button class="button quiet" onclick={leave}>{t.cancel}</button>
  </div>
  {#if pictures || draft.text.trim()}<p class="hint">{t.sendTime.replace("{time}", time)}</p>{/if}
{:else}
  {#if !status.configured}<p class="hint">{t.screenUntouched}</p>{/if}
  {#if info.can_turn_off}
    <label class="follow">
      <input type="checkbox" role="switch" checked={shown.on} onchange={(e) => screens.edit(info.id, { on: e.currentTarget.checked })} />
      {t.screenOn}
    </label>
  {/if}

  <section>
    <h3>{t.shows}</h3>
    <div class="contents" role="radiogroup" aria-label={t.shows}>
      {#each info.contents as content (content)}
        <label class={{ active: shown.content === content }}>
          <input type="radio" name="content" checked={shown.content === content} onchange={() => screens.edit(info.id, { content })} />
          <b>{names[content]}</b>
          <span>{about[content]}</span>
        </label>
      {/each}
    </div>
  </section>

  {#if shown.content === "cycle"}
    <section>
      <h3>{t.toCycle}</h3>
      <div class="checks">
        {#each info.contents.filter((c) => c !== "cycle") as content (content)}
          <label><input type="checkbox" checked={shown.cycle.includes(content)} onchange={(e) => {
            toggleCycle(content, e.currentTarget.checked);
            e.currentTarget.checked = status.state.cycle.includes(content);
          }} />{names[content]}</label>
        {/each}
      </div>
    </section>
  {/if}

  {#if uses("picture") && status.progress === null}
    <section>
      {#if shown.content === "cycle"}<h3>{t.showPicture}</h3>{/if}
      {#if !status.picture && shown.content === "picture"}<p class="hint">{t.noPicture}</p>{/if}
      {#if !screens.sends}<p class="hint">{t.pictureFromPc}</p>{:else}<div class="row">
        <button class="button" disabled={picking} onclick={choose}>{status.picture ? t.otherPicture : t.choosePicture}</button>
        <button class="button quiet" onclick={edit}>{t.writeText}</button>
        {#if status.picture}<button class="button quiet" onclick={() => screens.forget(info.id)}>{t.dropPicture}</button>{/if}
      </div>{/if}
    </section>
  {/if}

  {#if uses("picture") && !info.readings_on_picture}<p class="hint">{t.notOverPicture}</p>{/if}
  {#if uses("picture") && info.readings_on_picture}
    <section>
      <label class="follow">
        <input type="checkbox" role="switch" checked={shown.over_picture} onchange={(e) => screens.edit(info.id, { over_picture: e.currentTarget.checked })} />
        {t.overPicture}
      </label>
      {#if over}
        <p class="hint">{t.aboutOverPicture}</p>
        {@render slider(t.placeAcross, `${Math.round((shown.place[0] / room[0]) * 100)} %`, shown.place[0], 0, room[0], 1, (v) => put([v, shown.place[1]]))}
        {@render slider(t.placeDown, `${Math.round((shown.place[1] / room[1]) * 100)} %`, shown.place[1], 0, room[1], 1, (v) => put([shown.place[0], v]))}
      {/if}
    </section>
  {/if}

  {#if uses("readings")}
    <section>
      <h3>{t.look}</h3>
      <div class="sources" role="radiogroup" aria-label={t.look}>
        {#each info.looks as _, i (i)}
          <label class={{ active: shown.look === i }}><input type="radio" name="look" checked={shown.look === i} onchange={() => screens.edit(info.id, { look: i })} />{i + 1}</label>
        {/each}
      </div>
    </section>
  {/if}
  {#if uses("readings") || over}
    <section>
      <h3>{t.toShow}</h3>
      <div class="checks">
        {#each known as reading (reading)}
          <label><input type="checkbox" checked={shown.readings.includes(reading)} onchange={(e) => toggleReading(reading, e.currentTarget.checked)} />{readingName(reading)}</label>
        {/each}
      </div>
      {#if !shownReadings(status).length}<p class="hint">{t.noReading}</p>{/if}
      {#if info.round}<p class="hint">{known.includes("temperature") ? t.coolerFans : t.noTemperature}</p>{/if}
    </section>
  {/if}

  {#if changing}
    <section>
      {@render slider(t.everySeconds, `${Math.min(shown.seconds, info.max_seconds)} s`, Math.min(shown.seconds, info.max_seconds), 1, info.max_seconds, 1, (v) => screens.edit(info.id, { seconds: v }))}
      <p class="hint">{t.oneByOne}</p>
    </section>
  {/if}

  {#if (uses("readings") && info.tinted) || over}<ColorField value={shown.color} onchange={(next) => screens.edit(info.id, { color: next })} />{/if}
{/if}

<style>
  canvas {
    justify-self: center;
    align-self: center;
    width: 100%;
    border-radius: 14px;
    box-shadow: 0 0 0 1px var(--edge);
  }
  .round {
    width: 190px;
    border-radius: 50%;
  }
  .movable {
    cursor: move;
    touch-action: none;
  }
  .sending {
    display: grid;
    gap: 8px;
    justify-items: start;
  }
  .sending span {
    display: flex;
    justify-content: space-between;
    width: 100%;
    font-weight: 540;
  }
  progress {
    appearance: none;
    width: 100%;
    height: 8px;
  }
  progress::-webkit-progress-bar {
    border-radius: 4px;
    background: #10151e;
    box-shadow: 0 0 0 1px var(--edge);
  }
  progress::-webkit-progress-value {
    border-radius: 4px;
    background: var(--ink);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .button {
    display: inline-flex;
    align-items: center;
    height: 34px;
    padding: 0 14px;
    border-radius: 17px;
    font-weight: 560;
    color: var(--metal);
    background: var(--ink);
    cursor: pointer;
  }
  .button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .quiet {
    color: var(--ink);
    background: rgb(255 255 255 / 0.12);
  }
  section {
    display: grid;
    gap: 10px;
  }
  h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--ink-soft);
  }
  .contents {
    display: grid;
    gap: 4px;
    padding: 4px;
    border-radius: 18px;
    background: rgb(10 14 20 / 0.35);
  }
  .contents label {
    display: grid;
    gap: 1px;
    padding: 8px 12px;
    border-radius: 14px;
    cursor: pointer;
  }
  .contents b {
    font-weight: 600;
  }
  .contents span {
    font-size: 12.5px;
    line-height: 1.3;
    color: var(--ink-soft);
  }
  .contents .active {
    background: rgb(255 255 255 / 0.17);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3);
  }
  .contents label:has(:focus-visible) {
    outline: 2px solid var(--ink);
  }
  .contents input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  details[open] {
    display: grid;
    gap: 10px;
  }
  details > .pick {
    margin-top: 10px;
  }
  summary {
    font-weight: 540;
    cursor: pointer;
  }
  .checks {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 9px 12px;
    font-weight: 500;
    font-size: 13px;
  }
  .checks label {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .checks input {
    flex: none;
    width: 17px;
    height: 17px;
    accent-color: var(--ink);
    cursor: pointer;
  }
  .pick {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 540;
  }
  .pick input {
    width: 52px;
    height: 30px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .pick input::-webkit-color-swatch {
    border: 0;
    border-radius: 12px;
    box-shadow: 0 0 0 1px var(--edge);
  }
  textarea {
    padding: 9px 12px;
    border: 0;
    border-radius: 14px;
    font: inherit;
    color: inherit;
    background: rgb(10 14 20 / 0.45);
    box-shadow: inset 0 0 0 1px var(--edge);
    resize: none;
    user-select: text;
  }
</style>
