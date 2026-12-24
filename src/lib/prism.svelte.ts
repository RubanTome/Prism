import { connect, type Backend } from "./api";
import { t } from "./i18n";
import type { DeviceInfo, Frame, Lighting, LightingState } from "./types";

/** Enough for smooth light without keeping the interface busy. */
const FRAME_INTERVAL = 50;

class Prism {
  ready = $state(false);
  failed = $state(false);
  version = $state("");
  devices = $state.raw<DeviceInfo[]>([]);
  frame = $state.raw<Frame>({});
  lighting = $state<LightingState>({
    power: true,
    shared: { effect: "static", color: [0, 0, 0], brightness: 0, speed: 0 },
    overrides: {},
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

  resync() {
    this.lighting.overrides = {};
    this.#send();
  }

  togglePower() {
    this.lighting.power = !this.lighting.power;
    this.#send();
  }

  label(device: DeviceInfo) {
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
    for (;;) {
      if (!document.hidden) this.frame = await this.backend.frame();
      await new Promise((resolve) => setTimeout(resolve, FRAME_INTERVAL));
    }
  }
}

export const prism = new Prism();
