// Development only: a pretend Home Assistant for the card, at /card.html.
// ?old leaves out what Prism 0.8 does not send, ?off turns the PC off.
// ?refuse makes Home Assistant ignore the changes of the screens.
import { effects } from "../lib/effects";
import { en, fr } from "../lib/i18n";
import { screens as examples } from "../lib/mock";
import type { DeviceKind, Lighting } from "../lib/types";
import type { Hass, HassState } from "./home.svelte";
import "./main";

const asked = new URLSearchParams(location.search);
const french = asked.has("fr");
const words = french ? fr : en;
const list: [string, string, DeviceKind | null, number | null][] = [
  ["all", "All lights", null, null],
  ["aura-mainboard", "Example Board X", "motherboard", 3],
  ["corsair-ram", "Corsair Vengeance RGB Pro", "memory", 20],
  ["gigabyte-gpu-0", "AORUS RTX 3070 Ti MASTER", "gpu", 4],
  ["aorus-cooler-7a46", "AORUS Liquid Cooler", "cooler", 16],
  ["aura-header-1", "ARGB header 1", "case", 40],
  ["aura-header-2", "ARGB header 2", "case", 24],
  ["ducky-0356", "Ducky One 2 RGB TKL", "keyboard", 108],
  ["steelseries-150d", "SteelSeries QcK Prism", "mousepad", 2],
  ["alienware-1111", "Alienware AW2521HF", "monitor", 1],
];
const night: Lighting = { effect: "wave", color: [90, 0, 255], source: "palette", palette: [[90, 0, 255], [255, 40, 120]], brightness: 0.6, speed: 0.3 };
let shared: Lighting = { effect: "spectrum", color: [64, 120, 255], source: null, palette: [], brightness: 0.85, speed: 0.35 };
let own: Record<string, Lighting> = {};
let dark = new Set<string>();
let power = true;

/** A picture as Prism sends it: a BMP file of 16 bits, from the top. */
function bitmap(width: number, height: number) {
  const file = new DataView(new ArrayBuffer(66 + width * height * 2));
  file.setUint16(0, 0x424d);
  [66 + width * height * 2, 0, 66, 40, width, -height, 0x100001, 3].forEach((value, i) => file.setInt32(2 + i * 4, value, true));
  [0xf800, 0x07e0, 0x001f].forEach((value, i) => file.setInt32(54 + i * 4, value, true));
  for (let i = 0; i < width * height; i++) {
    const [x, y] = [(i % width) / width, Math.floor(i / width) / height];
    file.setUint16(66 + i * 2, ((x * 31) << 11) | ((y * 40) << 5) | 20, true);
  }
  return URL.createObjectURL(new Blob([file], { type: "image/bmp" }));
}
const lcds = examples.map((status, i) => ({
  slug: ["gigabyte-gpu-0", "aorus-cooler-7a46"][i],
  picture: bitmap(status.info.width, status.info.height),
  status: { ...status, configured: true, picture: { frames: 1, delay: 0, sent: true, number: 1 }, state: { ...status.state, content: i ? ("readings" as const) : ("picture" as const) } },
}));

const id = (slug: string) => `light.prism_${slug.replaceAll("-", "_")}`;
const name = (l: Lighting) => (JSON.stringify(l) === JSON.stringify(night) ? "Nuit" : words[l.effect]);

function states(): Hass["states"] {
  const all: Record<string, HassState> = { "number.prism_speed": { state: String(Math.round(shared.speed * 100)), attributes: {} } };
  for (const [slug, , kind, leds] of list) {
    const lighting = own[slug] ?? shared;
    const attributes: Record<string, unknown> = {
      effect_list: [...effects.map((e) => words[e.id]), "Nuit"],
      effect: name(lighting),
      rgb_color: lighting.color,
      brightness: lighting.brightness * 255,
    };
    if (!asked.has("old")) attributes.prism = { kind, leds, synced: kind && !own[slug], lighting };
    all[id(slug)] = { state: asked.has("off") ? "unavailable" : power && !dark.has(slug) ? "on" : "off", attributes };
  }
  if (asked.has("old")) return all;
  for (const { slug, picture, status } of lcds) {
    const name = id(slug).slice(6);
    const { readings: _, ...details } = status;
    // Home Assistant gives no attributes for what is unavailable.
    const say = (state: string, attributes: Record<string, unknown>) => (asked.has("off") ? { state: "unavailable", attributes: {} } : { state, attributes });
    all[`select.${name}_screen`] = say(status.state.content, { prism: { ...details, info: { ...status.info, id: slug }, set: `prism/demo/${slug}_screen/set` } });
    all[`sensor.${name}_readings`] = say("51", { prism: { readings: { temperature: 51, clock: 1905, usage: 64, fan: 1480, pump: 2420, threads: 16 } } });
    all[`image.${name}_picture`] = say("2026-01-01T00:00:00+00:00", { entity_picture: picture });
  }
  return all;
}

const entry = (entity_id: string, slug: string, original_name: string) => ({
  entity_id,
  unique_id: `prism_0123456789abcdef_${slug}`,
  platform: "mqtt",
  device_id: "pc",
  disabled_by: null,
  name: null,
  original_name,
});
const parts = lcds.flatMap(({ slug }) =>
  [["select", "screen"], ["sensor", "readings"], ["image", "picture"]].map(([kind, what]) => entry(`${kind}.${id(slug).slice(6)}_${what}`, `${slug}_${what}`, "")),
);
const calls: unknown[] = [];
const hass: Hass = {
  language: french ? "fr" : "en",
  states: states(),
  entities: {},
  devices: { pc: { name: "Prism", name_by_user: "PC Gamer" } },
  callWS: async <T>() =>
    (asked.has("none")
      ? []
      : [...list.map(([slug, label]) => entry(id(slug), slug, label)), entry("number.prism_speed", "speed", ""), entry("button.prism_sync", "sync", ""), ...parts]) as T,
  callService: async (domain, service, data) => {
    calls.push([domain, service, data]);
    await new Promise((resolve) => setTimeout(resolve, 150));
    const slug = list.find(([s]) => id(s) === data.entity_id)?.[0];
    const lcd = lcds.find((l) => data.topic === `prism/demo/${l.slug}_screen/set`);
    if (lcd && !asked.has("refuse")) lcd.status = { ...lcd.status, state: { ...lcd.status.state, ...JSON.parse(data.payload as string) } };
    if (domain === "button") own = {};
    if (domain === "number") shared = { ...shared, speed: (data.value as number) / 100 };
    if (slug) {
      const on = service === "turn_on";
      if (slug === "all") power = on;
      else if (on) dark.delete(slug);
      else dark.add(slug);
      let next = { ...(own[slug] ?? shared) };
      if (data.effect === "Nuit") next = night;
      else if (data.effect) next = { ...next, effect: effects.find((e) => words[e.id] === data.effect)!.id, source: null };
      if (data.rgb_color) {
        const still = next.effect === "cycle" || next.effect === "spectrum";
        next = { ...next, color: data.rgb_color as Lighting["color"], source: "single", effect: still ? "static" : next.effect };
      }
      if (data.brightness) next = { ...next, brightness: (data.brightness as number) / 255 };
      if (slug === "all") shared = next;
      else if (Object.keys(data).length > 1) own = { ...own, [slug]: next };
    }
    show();
  },
};

const card = document.createElement("prism-card") as HTMLElement & { setConfig(c: object): void; hass: Hass };
const show = () => (card.hass = { ...hass, states: states() });
card.setConfig({ type: "custom:prism-card" });
document.body.append(card);
show();
Object.assign(window, { calls });
