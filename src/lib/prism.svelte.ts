import { connect, type Backend } from "./api";
import { t } from "./i18n";
import { screens } from "./screens.svelte";
import type { ColorOrder, CustomMode, DeviceInfo, Frame, HomeForm, HomeStatus, Lighting, LightingState, Rgb, UpdateStatus } from "./types";

/** The engine sets the pace, 30 times a second. This only leaves it time to breathe. */
const FRAME_INTERVAL = 10;

class Prism {
  ready = $state(false);
  failed = $state(false);
  version = $state("");
  devices = $state.raw<DeviceInfo[]>([]);
  frame = $state.raw<Frame>({});
  update = $state.raw<UpdateStatus>({ step: "unknown", version: null, progress: 0, problem: null });
  home = $state.raw<HomeStatus>({ enabled: false, host: "", port: 1883, username: "", has_password: false, status: "off" });
  lighting = $state<LightingState>({
    power: true,
    shared: { effect: "static", color: [0, 0, 0], source: null, palette: [], brightness: 0, speed: 0 },
    overrides: {},
    off: [],
    led_counts: {},
    color_orders: {},
    delays: {},
    balances: {},
    modes: [],
  });
  /** Id of the device being edited, or null for all of them. */
  selected = $state<string | null>(null);

  backend!: Backend;
  #sending = false;

  get current(): Lighting {
    const own = this.selected ? this.lighting.overrides[this.selected] : undefined;
    return own ?? this.lighting.shared;
  }

  get overrideCount() {
    return Object.keys(this.lighting.overrides).length;
  }

  async start() {
    try {
      this.backend = await connect();
      const snapshot = await this.backend.snapshot();
      this.version = snapshot.version;
      this.devices = snapshot.devices;
      this.lighting = snapshot.lighting;
      this.backend.onLightingChanged((lighting) => (this.lighting = lighting));
      this.backend.onUpdateChanged((update) => (this.update = update));
      this.update = await this.backend.update();
      this.backend.onHomeChanged((home) => (this.home = home));
      this.home = await this.backend.home();
      await screens.start(this.backend);
      this.backend.onDevicesChanged(() => void this.#reload());
      this.ready = true;
      void this.#poll();
    } catch (error) {
      console.error(error);
      this.failed = true;
    }
  }

  /** Changes the selected device, or every synced one. */
  edit(change: Partial<Lighting>) {
    const next = { ...$state.snapshot(this.current), ...change } as Lighting;
    if (this.selected) this.lighting.overrides[this.selected] = next;
    else this.lighting.shared = next;
    this.#send();
  }

  setFollows(id: string, follows: boolean) {
    if (follows) delete this.lighting.overrides[id];
    else this.lighting.overrides[id] = $state.snapshot(this.lighting.shared) as Lighting;
    this.#send();
  }

  /** Leaves one device dark, or lights it again. */
  setOff(id: string, off: boolean) {
    this.lighting.off = this.lighting.off.filter((other) => other !== id);
    if (off) this.lighting.off.push(id);
    this.#send();
  }

  resync() {
    this.lighting.overrides = {};
    this.#send();
  }

  /** Saves the lighting being edited, in place of a mode with the same name. */
  saveMode(name: string) {
    const mode: CustomMode = { name, lighting: $state.snapshot(this.current) as Lighting };
    const at = this.lighting.modes.findIndex((m) => m.name === name);
    if (at < 0) this.lighting.modes.push(mode);
    else this.lighting.modes[at] = mode;
    this.#send();
  }

  deleteMode(name: string) {
    this.lighting.modes = this.lighting.modes.filter((m) => m.name !== name);
    this.#send();
  }

  ledCount(device: DeviceInfo) {
    return this.lighting.led_counts[device.id] ?? device.zones.reduce((sum, z) => sum + z.leds, 0);
  }

  setLedCount(id: string, count: number) {
    this.lighting.led_counts[id] = count;
    this.#send();
  }

  setColorOrder(id: string, order: ColorOrder) {
    if (order === "rgb") delete this.lighting.color_orders[id];
    else this.lighting.color_orders[id] = order;
    this.#send();
  }

  setDelay(id: string, delay: number) {
    if (delay) this.lighting.delays[id] = delay;
    else delete this.lighting.delays[id];
    this.#send();
  }

  setBalance(id: string, channel: number, percent: number) {
    const balance: Rgb = [...(this.lighting.balances[id] ?? [100, 100, 100])];
    balance[channel] = percent;
    if (balance.every((p) => p === 100)) delete this.lighting.balances[id];
    else this.lighting.balances[id] = balance;
    this.#send();
  }

  async detect() {
    await this.#show(await this.backend.detect());
  }

  async #reload() {
    await this.#show((await this.backend.snapshot()).devices);
  }

  async #show(devices: DeviceInfo[]) {
    this.devices = devices;
    await screens.reload();
    if (!this.devices.some((d) => d.id === this.selected)) this.selected = null;
  }

  async setHome(form: HomeForm) {
    await this.backend.setHome(form);
    this.home = await this.backend.home();
  }

  togglePower() {
    this.lighting.power = !this.lighting.power;
    this.#send();
  }

  label(device: DeviceInfo) {
    const header = /^aura-header-(\d+)$/.exec(device.id);
    if (header) return `${t.header} ${header[1]}`;
    return device.simulated ? t[device.kind] : device.name;
  }

  /** Groups the changes of one display frame into a single message. */
  #send() {
    if (this.#sending) return;
    this.#sending = true;
    requestAnimationFrame(() => {
      this.#sending = false;
      void this.backend.setLighting($state.snapshot(this.lighting) as LightingState);
    });
  }

  async #poll() {
    let seen = 0;
    for (;;) {
      // Nothing to draw in a hidden window.
      if (document.hidden) await new Promise((resolve) => document.addEventListener("visibilitychange", resolve, { once: true }));
      // Still lights give no answer, so they cost nothing.
      const next = await this.backend.frame(seen);
      if (next) [seen, this.frame] = next;
      await new Promise((resolve) => setTimeout(resolve, FRAME_INTERVAL));
    }
  }
}

export const prism = new Prism();
