// Development only: lets `npm run dev` show the interface without the Rust side.
import type { Backend } from "./api";
import { hueToRgb } from "./color";
import type { DeviceInfo, DeviceKind, Frame, LightingState, Rgb } from "./types";

const device = (kind: DeviceKind, name: string, leds: number): DeviceInfo => ({
  id: `demo-${kind}`,
  name,
  kind,
  zones: [{ name: "Main", leds }],
  simulated: true,
});

const devices = [
  device("motherboard", "Motherboard", 8),
  device("memory", "Memory", 20),
  device("gpu", "Graphics card", 12),
  device("cooler", "Liquid cooler", 16),
  device("case", "Case fans", 24),
];

let lighting: LightingState = {
  power: true,
  shared: { effect: "spectrum", color: [64, 120, 255], brightness: 0.85, speed: 0.35 },
  overrides: {},
};

export const mock: Backend = {
  snapshot: async () => ({ version: "0.0.0-dev", devices, lighting: structuredClone(lighting) }),
  setLighting: async (next) => {
    lighting = next;
  },
  frame: async () => {
    const phase = performance.now() / 4000;
    const frame: Frame = {};
    for (const { id, zones } of devices) {
      const l = lighting.overrides[id] ?? lighting.shared;
      const level = lighting.power ? l.brightness : 0;
      const moving = l.effect === "spectrum" || l.effect === "cycle";
      frame[id] = Array.from({ length: zones[0].leds }, (_, i) => {
        const at = l.effect === "spectrum" ? i / zones[0].leds - phase : phase;
        return (moving ? hueToRgb(at) : l.color).map((v) => Math.round(v * level)) as Rgb;
      });
    }
    return frame;
  },
  scan: async () => ({
    motherboard: "Example Board X",
    graphics: [{ name: "Example GPU", pci_id: "PCI\\VEN_0000&DEV_0000" }],
    usb: [
      { vendor_id: 0x0b05, product_id: 0x19af, usage_page: 0xff72, usage: 0xa1, interface: 2, name: "AURA LED Controller", family: "ASUS Aura motherboard" },
      { vendor_id: 0x046d, product_id: 0xc548, usage_page: 1, usage: 6, interface: 0, name: "USB Receiver", family: null },
    ],
    problems: [],
  }),
  onLightingChanged: () => {},
  window: () => {},
};
