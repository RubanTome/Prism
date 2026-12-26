// The small screens of the devices: their settings, and what they show now.
import type { Backend } from "./api";
import { atOnce, contents, drawMascot, drawOver, drawReading, fromPixels, shownReadings } from "./screen-art";
import type { Reading, ScreenContent, ScreenState, ScreenStatus } from "./types";

/** Every change is written to the disk, so a slider sends only some of them. */
const SEND_AFTER = 150;
/** An animation in the window never goes faster than this, in milliseconds. */
const FASTEST = 66;

/** What is needed to show the screens. Only the window can also send pictures. */
type Source = Pick<Backend, "screens" | "setScreen" | "screenPicture" | "onScreenChanged"> &
  Partial<Pick<Backend, "pickPicture" | "setScreenPicture" | "sendScreenPicture" | "forgetScreenPicture">>;

/** What a screen shows, as a picture. `number` grows each time it is drawn again. */
export interface Face {
  canvas: HTMLCanvasElement;
  number: number;
}

interface Player {
  face: Face;
  timer: number;
  /** Which picture `pixels` holds. */
  held: number;
  pixels: Uint8Array;
  step: number;
  /** What the timer goes through. When it changes, it starts again. */
  show: string;
}

export class Screens {
  list = $state.raw<ScreenStatus[]>([]);
  faces = $state.raw<Record<string, Face>>({});
  /** Whether pictures can be sent from here. */
  sends = $state(false);
  #backend!: Source;
  #resting = false;
  #waiting = new Map<string, number>();
  #players = new Map<string, Player>();

  async start(backend: Source) {
    this.#backend = backend;
    this.sends = !!backend.pickPicture;
    backend.onScreenChanged((status) => this.#receive(status));
    // What was put off while nobody could see it
    document.addEventListener("visibilitychange", () => {
      this.#wake();
    });
    // A canvas does not wait for a font by itself.
    await document.fonts.load('700 20px "Mona Sans Variable"').catch(() => []);
    await this.reload();
  }

  #wake() {
    if (!document.hidden && !this.#resting) this.list.forEach((status) => void this.#play(status));
  }

  /** Stops what moves by itself while nobody can see it. */
  rest(resting: boolean) {
    this.#resting = resting;
    this.#wake();
  }

  /** The faces that are really on the screens: nobody knows what an untouched one shows. */
  get known() {
    return Object.fromEntries(this.list.filter((s) => s.configured && this.faces[s.info.id]).map(({ info }) => [info.id, this.faces[info.id]]));
  }

  async reload() {
    this.list = await this.#backend.screens();
    for (const [id, player] of this.#players) {
      clearTimeout(player.timer);
      if (!this.list.some((s) => s.info.id === id)) this.#players.delete(id);
    }
    this.faces = {};
    this.list.forEach((status) => void this.#play(status));
  }

  of = (id: string | undefined) => this.list.find((s) => s.info.id === id);

  #receive(status: ScreenStatus) {
    const { id } = status.info;
    // What the user is changing right now is newer.
    const mine = this.#waiting.has(id) ? this.of(id)?.state : undefined;
    this.#put(mine ? { ...status, state: mine } : status);
  }

  #put(status: ScreenStatus) {
    this.list = this.list.map((s) => (s.info.id === status.info.id ? status : s));
    void this.#play(status);
  }

  edit(id: string, change: Partial<ScreenState>) {
    const status = this.of(id);
    if (!status) return;
    this.#put({ ...status, configured: true, state: { ...status.state, ...change } });
    if (!this.#waiting.has(id)) this.#waiting.set(id, window.setTimeout(() => void this.#flush(id), SEND_AFTER));
  }

  async #flush(id: string) {
    if (!this.#waiting.has(id)) return;
    clearTimeout(this.#waiting.get(id));
    this.#waiting.delete(id);
    await this.#backend.setScreen(id, this.of(id)!.state);
  }

  pick = () => this.#backend.pickPicture!();

  async send(id: string, delay: number, turn: number, pixels: Uint8Array) {
    await this.#flush(id);
    await this.#backend.setScreenPicture!(id, delay, turn, pixels);
  }

  retry(id: string) {
    const status = this.of(id);
    if (status?.picture && !status.picture.sent) void this.#backend.sendScreenPicture!(id);
    else if (status) this.edit(id, {});
  }

  async forget(id: string) {
    await this.#flush(id);
    await this.#backend.forgetScreenPicture!(id);
  }

  picture = async (id: string) => new Uint8Array(await this.#backend.screenPicture(id));

  /** Draws what a screen shows, then again when that changes by itself. */
  async #play(status: ScreenStatus): Promise<void> {
    const { info, state, picture } = status;
    let player = this.#players.get(info.id);
    if (!player) {
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [info.width, info.height];
      // Read by the graphics card again and again: it stays in normal memory.
      canvas.getContext("2d", { willReadFrequently: true });
      player = { face: { canvas, number: 0 }, timer: 0, held: 0, pixels: new Uint8Array(), step: 0, show: "" };
      this.#players.set(info.id, player);
    }
    const list = state.on ? contents(status) : [];
    if (list.includes("picture") && picture && player.held !== picture.number) {
      player.held = picture.number;
      player.pixels = await this.picture(info.id);
      // Something newer may have come meanwhile.
      const now = this.of(info.id);
      if (now && now !== status) return this.#play(now);
    } else if (!picture) [player.held, player.pixels] = [0, new Uint8Array()];

    const all = shownReadings(status);
    const chosen = atOnce(status) ? [...all].sort((a, b) => Number(a === "name") - Number(b === "name")).slice(0, 1) : all;
    const steps = list.flatMap((content): { content: ScreenContent; reading?: Reading }[] =>
      (content === "readings" || (content === "picture" && state.over_picture)) && chosen.length ? chosen.map((reading) => ({ content, reading })) : [{ content }],
    );
    const show = JSON.stringify([steps, state.seconds, player.held]);
    // A new reading of the same kind does not start everything again.
    if (show !== player.show) {
      [player.show, player.step] = [show, 0];
      clearTimeout(player.timer);
      player.timer = 0;
    }

    const { canvas } = player.face;
    const pen = canvas.getContext("2d")!;
    const now = steps.length ? steps[Math.floor(player.step) % steps.length] : null;
    const frames = now?.content === "picture" && picture ? Math.min(picture.frames, player.pixels.length / (info.width * info.height * 2)) : 0;
    if (!now) {
      pen.fillStyle = "#000";
      pen.fillRect(0, 0, info.width, info.height);
    } else if (frames) {
      const delay = Math.max(20, picture!.delay);
      fromPixels(pen, info, player.pixels, Math.floor(performance.now() / delay) % frames);
      if (now.reading) drawOver(pen, status, now.reading);
    } else if (now.content === "mascot") drawMascot(pen, info);
    else drawReading(pen, status, now.reading);
    player.face = { canvas, number: player.face.number + 1 };
    this.faces = { ...this.faces, [info.id]: player.face };

    const moving = frames > 1;
    if (player.timer || document.hidden || this.#resting || (steps.length < 2 && !moving)) return;
    const turn = state.seconds * 1000;
    const wait = moving ? Math.max(FASTEST, picture!.delay) : turn;
    player.timer = window.setTimeout(() => {
      player.timer = 0;
      player.step += steps.length > 1 ? Math.min(1, wait / turn) : 0;
      const next = this.of(info.id);
      if (next) void this.#play(next);
    }, wait);
  }
}

/** Those of the window. The card has its own, one for each PC. */
export const screens = new Screens();
