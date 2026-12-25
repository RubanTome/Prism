// Development only: lets `npm run dev` show the interface without the Rust side.
import type { Backend } from "./api";
import { hueToRgb } from "./color";
import type { DeviceInfo, DeviceKind, Frame, HomeStatus, LightingState, Rgb, UpdateStatus } from "./types";

const device = (kind: DeviceKind, name: string, leds: number): DeviceInfo => ({
  id: `demo-${kind}`,
  name,
  kind,
  zones: [{ name: "Main", leds }],
  max_leds: null,
  simulated: true,
});

const devices = [
  device("motherboard", "Motherboard", 8),
  device("memory", "Memory", 20),
  device("gpu", "Graphics card", 12),
  device("cooler", "Liquid cooler", 16),
  { ...device("case", "ARGB header 1", 40), id: "aura-header-1", max_leds: 120, simulated: false },
  { ...device("case", "ARGB header 2", 24), id: "aura-header-2", max_leds: 120, simulated: false },
  device("keyboard", "Keyboard", 108),
  device("mousepad", "Mouse mat", 2),
  device("monitor", "Monitor", 1),
];

let lighting: LightingState = {
  power: true,
  shared: { effect: "spectrum", color: [64, 120, 255], source: null, palette: [], brightness: 0.85, speed: 0.35 },
  overrides: {},
  off: [],
  led_counts: {},
  color_orders: {},
  delays: {},
  modes: [],
};

let home: HomeStatus = { enabled: false, host: "", port: 1883, username: "", has_password: false, status: "off" };
let showHome = (_: HomeStatus) => {};

let update: UpdateStatus = { step: "available", version: "9.9.9", progress: 0, problem: null };
let showUpdate = (_: UpdateStatus) => {};
const setUpdate = (change: Partial<UpdateStatus>) => showUpdate((update = { ...update, ...change }));
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

let lastFrame = "";
let frameNumber = 0;

export const mock: Backend = {
  snapshot: async () => ({ version: "0.0.0-dev", devices, lighting: structuredClone(lighting) }),
  setLighting: async (next) => {
    lighting = next;
  },
  frame: async (seen) => {
    const phase = performance.now() / 4000;
    const frame: Frame = {};
    for (const { id, zones } of devices) {
      const l = lighting.overrides[id] ?? lighting.shared;
      const level = lighting.power && !lighting.off.includes(id) ? l.brightness : 0;
      const moving = l.effect === "spectrum" || l.effect === "cycle";
      frame[id] = Array.from({ length: zones[0].leds }, (_, i) => {
        const at = l.effect === "cycle" ? phase : i / zones[0].leds - (moving ? phase : 0);
        const source = l.source ?? (moving ? "rainbow" : "single");
        const color = source === "rainbow" ? hueToRgb(at) : (source === "palette" && l.palette[Math.floor((((at % 1) + 1) % 1) * l.palette.length)]) || l.color;
        return color.map((v) => Math.round(v * level)) as Rgb;
      });
    }
    const text = JSON.stringify(frame);
    if (text === lastFrame && seen === frameNumber) return null;
    lastFrame = text;
    return [++frameNumber, frame];
  },
  scan: async () => ({
    motherboard: "Example Board X",
    graphics: [{ name: "Example GPU", pci_id: "PCI\\VEN_0000&DEV_0000" }],
    memory: [{ maker: "Corsair", part: "CMW16GX4M2C3200C16", family: "Corsair Vengeance RGB Pro", supported: true }],
    memory_access: "driverMissing",
    usb: [
      { vendor_id: 0x0b05, product_id: 0x19af, usage_page: 0xff72, usage: 0xa1, interface: 2, name: "AURA LED Controller", family: "ASUS Aura motherboard", supported: true },
      { vendor_id: 0x046d, product_id: 0xc548, usage_page: 1, usage: 6, interface: 0, name: "USB Receiver", family: null, supported: false },
      { vendor_id: 0x1044, product_id: 0x7a46, usage_page: 0xff00, usage: 1, interface: 1, name: "USB-MASS STORAGE", family: "Gigabyte AORUS Liquid Cooler", supported: true },
    ],
    drivers: ["ASUS Aura: 19AF ready, firmware EXAMPLE"],
    conflicts: ["SignalRGB"],
    problems: [],
  }),
  detect: async () => devices,
  enableMemory: async () => {},
  onLightingChanged: () => {},
  update: async () => update,
  checkUpdate: async () => {
    setUpdate({ step: "checking", problem: null });
    await wait(600);
    setUpdate({ step: "available", version: "9.9.9" });
  },
  installUpdate: async () => {
    for (let progress = 0; progress <= 100; progress += 4) {
      setUpdate({ step: "downloading", progress, problem: null });
      await wait(80);
    }
    setUpdate({ step: "installing" });
    await wait(1500);
    setUpdate({ step: "available", problem: "install" });
  },
  onUpdateChanged: (handler) => {
    showUpdate = handler;
  },
  home: async () => home,
  setHome: async ({ password, ...form }) => {
    const has_password = password === null ? home.has_password : password !== "";
    home = { ...form, has_password, status: form.enabled ? "connecting" : "off" };
    if (form.enabled) setTimeout(() => showHome((home = { ...home, status: "connected" })), 900);
  },
  onHomeChanged: (handler) => {
    showHome = handler;
  },
  window: () => {},
};
