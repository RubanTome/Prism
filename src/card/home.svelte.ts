// Finds the lights of Prism in Home Assistant, and controls them.
import { effects } from "../lib/effects";
import { en, fr, t } from "../lib/i18n";
import { Screens } from "../lib/screens.svelte";
import type { DeviceInfo, DeviceKind, Effect, Lighting, Rgb, ScreenState, ScreenStatus } from "../lib/types";

export interface HassState {
  state: string;
  attributes: Record<string, unknown>;
}

/** The part of the `hass` object that the card uses. */
export interface Hass {
  language: string;
  states: Record<string, HassState | undefined>;
  /** Replaced when an entity is added, renamed or removed. */
  entities: unknown;
  devices: Record<string, { name?: string | null; name_by_user?: string | null } | undefined>;
  callWS<T>(message: { type: string }): Promise<T>;
  callService(domain: string, service: string, data: Record<string, unknown>): Promise<unknown>;
}

export interface Config {
  title?: string;
  /** Only needed when several PCs run Prism. */
  device_id?: string;
}

interface Entry {
  entity_id: string;
  unique_id: string;
  platform: string;
  device_id: string | null;
  disabled_by: string | null;
  name: string | null;
  original_name: string | null;
}

/** What Prism adds to its lights since 0.9. */
interface Details {
  kind: DeviceKind | null;
  leds: number | null;
  synced: boolean | null;
  lighting: Lighting;
}

/** What Prism says about a small screen since 0.12, all but its readings. */
interface ScreenDetails extends Omit<ScreenStatus, "readings"> {
  /** The topic that takes changes. */
  set: string;
}

export interface Light {
  entity: string;
  on: boolean;
  lighting: Lighting;
  /** The saved mode in use, by name. */
  mode: string | null;
  /** False when it has its own lighting, null when Prism does not say. */
  synced: boolean | null;
}

interface Change {
  on?: boolean;
  color?: Rgb;
  brightness?: number;
  /** As Home Assistant lists it. */
  effect?: string;
}

/** Dragging sends this often at most. */
const BURST = 150;
/** How long a change is trusted before the answer of Prism. */
const TRUST = 1500;

// Older versions do not say what a device is, but its identifier does.
const KINDS: [string, DeviceKind, number][] = [
  ["aura-mainboard", "motherboard", 8],
  ["aura-header", "case", 24],
  ["corsair-ram", "memory", 20],
  ["gigabyte-gpu", "gpu", 12],
  ["aorus-cooler", "cooler", 16],
  ["ducky", "keyboard", 132],
  ["steelseries", "mousepad", 2],
  ["alienware", "monitor", 1],
];

function effectNamed(name: unknown): Effect | null {
  return effects.find(({ id }) => fr[id] === name || en[id] === name)?.id ?? null;
}

export class Home {
  config = $state.raw<Config>({});
  loaded = $state(false);
  selected = $state<string | null>(null);
  #hass = $state.raw<Hass | null>(null);
  #entries = $state.raw<Entry[]>([]);
  /** Changes not confirmed yet, by entity. */
  #changes = $state.raw<Record<string, Change>>({});
  #speed = $state<number | null>(null);
  #registry: unknown;
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #waiting = new Map<string, () => void>();

  /** The small screens, by the same ids as the devices. */
  screens = new Screens();
  #showScreen = (_: ScreenStatus) => {};
  /** What each screen was read from, to skip those that did not change. */
  #read = new Map<string, unknown[]>();
  /** Screen settings not confirmed yet. */
  #asked = new Map<string, ScreenState>();

  constructor() {
    void this.screens.start({
      screens: async () => this.#screenIds().map((id) => this.#screen(id)!),
      setScreen: async (id, state) => this.#setScreen(id, state),
      screenPicture: (id) => this.#picture(id),
      onScreenChanged: (handler) => (this.#showScreen = handler),
    });
  }

  /** Called for every change in the whole house, so most are ignored. */
  update(hass: Hass) {
    const old = this.#hass;
    if (this.#registry !== hass.entities) {
      this.#registry = hass.entities;
      void this.#find(hass);
    } else if (old && old.devices === hass.devices && this.#entries.every(({ entity_id: id }) => old.states[id] === hass.states[id])) {
      return;
    }
    this.#hass = hass;
    this.#readScreens();
  }

  async #find(hass: Hass) {
    try {
      const all = await hass.callWS<Entry[]>({ type: "config/entity_registry/list" });
      this.#entries = all.filter((e) => e.platform === "mqtt" && !e.disabled_by && /^prism_[0-9a-f]+_/.test(e.unique_id));
    } catch (error) {
      console.error("Prism card:", error);
    }
    this.loaded = true;
    this.#readScreens();
  }

  /** The entities of one PC, by what they are for. */
  #own = $derived.by(() => {
    const device = this.config.device_id ?? this.#entries[0]?.device_id;
    const own = this.#entries.filter((e) => e.device_id === device);
    return new Map(own.map((e) => [e.unique_id.replace(/^prism_[0-9a-f]+_/, ""), e]));
  });

  found = $derived(this.#own.has("all"));
  #entity = (slug: string) => this.#own.get(slug)?.entity_id ?? "";
  #state = (entity: string) => this.#hass?.states[entity];
  online = $derived(!["unavailable", "unknown", undefined].includes(this.#state(this.#entity("all"))?.state));

  title = $derived.by(() => {
    const device = this.#hass?.devices[this.#own.get("all")?.device_id ?? ""];
    return this.config.title || device?.name_by_user || device?.name || "Prism";
  });

  devices = $derived.by<DeviceInfo[]>(() => {
    const devices: DeviceInfo[] = [];
    for (const [slug, entry] of this.#own) {
      if (slug === "all" || !entry.entity_id.startsWith("light.")) continue;
      const details = this.#details(entry.entity_id);
      const name = entry.name ?? entry.original_name ?? entry.entity_id;
      const [, kind, leds] = KINDS.find(([start]) => slug.startsWith(start)) ?? [
        "",
        (slug.startsWith("demo-") ? slug.slice(5) : "other") as DeviceKind,
        16,
      ];
      const count = details?.leds ?? (kind === "keyboard" && name.includes("TKL") ? 108 : leds);
      devices.push({
        id: slug,
        name,
        kind: details?.kind ?? kind,
        zones: [{ name: "", leds: count }],
        max_leds: null,
        simulated: false,
      });
    }
    return devices.sort((a, b) => a.id.localeCompare(b.id));
  });

  #details(entity: string) {
    return this.#state(entity)?.attributes.prism as Details | undefined;
  }

  speed = $derived.by(() => {
    const sent = Number(this.#state(this.#entity("speed"))?.state);
    return this.#speed ?? (Number.isFinite(sent) ? sent / 100 : 0.35);
  });

  light(slug: string | null): Light {
    const entity = this.#entity(slug ?? "all");
    const state = this.#state(entity);
    const details = this.#details(entity);
    const { rgb_color, brightness, effect } = state?.attributes ?? {};
    // Prism 0.8 only gives what Home Assistant shows for any light.
    const lighting: Lighting = details
      ? { ...details.lighting }
      : {
          effect: effectNamed(effect) ?? "static",
          color: (rgb_color as Rgb | undefined) ?? [255, 255, 255],
          source: null,
          palette: [],
          brightness: ((brightness as number | undefined) ?? 255) / 255,
          speed: this.speed,
        };
    if (this.#speed !== null && (!details || details.synced !== false)) lighting.speed = this.#speed;
    const list = this.#list(state);
    let mode = typeof effect === "string" && list.modes.includes(effect) ? effect : null;
    let on = state?.state === "on";

    const change = this.#changes[entity];
    if (change) {
      on = change.on ?? on;
      if (change.effect !== undefined) {
        mode = list.modes.includes(change.effect) ? change.effect : null;
        if (!mode) Object.assign(lighting, { effect: effectNamed(change.effect) ?? lighting.effect, source: null });
      }
      if (change.color) {
        const moves = lighting.effect !== "cycle" && lighting.effect !== "spectrum";
        Object.assign(lighting, { color: change.color, source: "single", effect: moves ? lighting.effect : "static" });
        mode = null;
      }
      lighting.brightness = change.brightness ?? lighting.brightness;
    }
    return { entity, on, lighting, mode, synced: details?.synced ?? null };
  }

  /** Prism lists its effects first, then the modes. */
  #list(state: HassState | undefined) {
    const all = (state?.attributes.effect_list as string[] | undefined) ?? [];
    return { effects: all.slice(0, effects.length), modes: all.slice(effects.length) };
  }

  // Home Assistant drops the list of effects of a light that is unavailable only.
  modes = $derived(this.#list(this.#state(this.#entity("all"))).modes);

  /** Tells Home Assistant at most once per burst, the newest change last. */
  #later(key: string, send: () => void) {
    if (this.#waiting.has(key)) {
      this.#waiting.set(key, send);
      return;
    }
    send();
    this.#waiting.set(key, () => {});
    const next = () => {
      const newest = this.#waiting.get(key)!;
      this.#waiting.delete(key);
      if (newest !== idle) this.#later(key, newest);
    };
    const idle = this.#waiting.get(key)!;
    setTimeout(next, BURST);
  }

  #forget(key: string, forget: () => void) {
    clearTimeout(this.#timers.get(key));
    this.#timers.set(key, setTimeout(forget, TRUST));
  }

  #call(domain: string, service: string, data: Record<string, unknown>) {
    this.#hass?.callService(domain, service, data).catch((error) => console.error("Prism card:", error));
  }

  change(slug: string | null, change: Change) {
    const entity = this.#entity(slug ?? "all");
    const { effect, color, ...rest } = this.#changes[entity] ?? {};
    // A new effect brings its own colours back.
    const kept = change.effect === undefined ? { effect, color, ...rest } : rest;
    this.#changes = { ...this.#changes, [entity]: { ...kept, on: true, ...change } };
    this.#forget(entity, () => {
      const { [entity]: _, ...others } = this.#changes;
      this.#changes = others;
    });

    if (change.on === false) return this.#later(`${entity} power`, () => this.#call("light", "turn_off", { entity_id: entity }));
    const data: Record<string, unknown> = { entity_id: entity };
    if (change.color) data.rgb_color = change.color;
    // Zero would turn the light off.
    if (change.brightness !== undefined) data.brightness = Math.max(1, Math.round(change.brightness * 255));
    if (change.effect !== undefined) data.effect = change.effect;
    const what = change.on ? "power" : Object.keys(change).join();
    this.#later(`${entity} ${what}`, () => this.#call("light", "turn_on", data));
  }

  choose(slug: string | null, effect: Effect) {
    const { effects: names } = this.#list(this.#state(this.#entity(slug ?? "all")));
    const name = names.find((n) => effectNamed(n) === effect);
    if (name) this.change(slug, { effect: name });
  }

  // ---- The small screens ----

  #screenIds = () => [...this.#own.keys()].filter((k) => k.endsWith("_screen") && this.#screenDetails(k.slice(0, -7))).map((k) => k.slice(0, -7));

  #screenDetails = (id: string) => this.#state(this.#entity(`${id}_screen`))?.attributes.prism as ScreenDetails | undefined;

  #screen(id: string): ScreenStatus | undefined {
    const details = this.#screenDetails(id);
    if (!details) return;
    const { set: _, ...status } = details;
    const asked = this.#asked.get(id);
    const readings = this.#state(this.#entity(`${id}_readings`))?.attributes.prism as Pick<ScreenStatus, "readings"> | undefined;
    // The time of the picture that Home Assistant holds: Prism tells of a new one before sending it.
    const number = Date.parse(this.#state(this.#entity(`${id}_picture`))?.state ?? "") || 0;
    return {
      ...status,
      info: { ...status.info, id },
      state: asked ?? status.state,
      configured: status.configured || !!asked,
      // Home Assistant only gets the first image.
      picture: status.picture && { ...status.picture, frames: 1, number },
      readings: readings?.readings ?? {},
    };
  }

  #readScreens() {
    const ids = this.#screenIds();
    if (ids.join() !== this.screens.list.map((s) => s.info.id).join()) {
      this.#read.clear();
      void this.screens.reload();
    }
    for (const id of ids) {
      const from = ["screen", "readings", "picture"].map((what) => this.#state(this.#entity(`${id}_${what}`)));
      const old = this.#read.get(id);
      this.#read.set(id, from);
      if (old && from.some((state, i) => state !== old[i])) this.#refresh(id);
    }
  }

  #refresh(id: string) {
    const status = this.#screen(id);
    if (status) this.#showScreen(status);
  }

  #setScreen(id: string, state: ScreenState) {
    const details = this.#screenDetails(id);
    if (!details) return;
    // From what was asked last, which Prism may not have confirmed yet.
    const before = this.#asked.get(id) ?? details.state;
    const changes = Object.entries(state).filter(([key, value]) => JSON.stringify(value) !== JSON.stringify(before[key as keyof ScreenState]));
    this.#asked.set(id, state);
    this.#forget(`${id} screen`, () => {
      this.#asked.delete(id);
      this.#refresh(id);
    });
    // Nothing new still wakes a screen that Prism never touched.
    this.#call("mqtt", "publish", { topic: details.set, payload: JSON.stringify(Object.fromEntries(changes)) });
  }

  /** The pixels in the BMP file that Prism sent. */
  async #picture(id: string) {
    const address = this.#state(this.#entity(`${id}_picture`))?.attributes.entity_picture;
    try {
      if (typeof address !== "string") return new ArrayBuffer(0);
      const answer = await fetch(address);
      if (!answer.ok) throw new Error(`picture: ${answer.status}`);
      const file = await answer.arrayBuffer();
      return file.slice(new DataView(file).getUint32(10, true));
    } catch (error) {
      console.error("Prism card:", error);
      return new ArrayBuffer(0);
    }
  }

  setSpeed(speed: number) {
    this.#speed = speed;
    this.#forget("speed", () => (this.#speed = null));
    const data = { entity_id: this.#entity("speed"), value: Math.round(speed * 100) };
    this.#later("speed", () => this.#call("number", "set_value", data));
  }

  sync() {
    this.#call("button", "press", { entity_id: this.#entity("sync") });
  }

  label = (device: DeviceInfo) => {
    const header = /^aura-header-(\d+)$/.exec(device.id);
    return header ? `${t.header} ${header[1]}` : device.name;
  };
}
