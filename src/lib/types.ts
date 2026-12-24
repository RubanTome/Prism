// Mirrors the types serialised by prism-core and src-tauri.

export type Rgb = [number, number, number];
export type Effect = "static" | "breathing" | "cycle" | "spectrum" | "wave";
export type DeviceKind = "motherboard" | "memory" | "gpu" | "cooler" | "case" | "other";
export type Frame = Record<string, Rgb[]>;

export interface Lighting {
  effect: Effect;
  color: Rgb;
  brightness: number;
  speed: number;
}

export interface LightingState {
  power: boolean;
  shared: Lighting;
  overrides: Record<string, Lighting>;
}

export interface DeviceInfo {
  id: string;
  name: string;
  kind: DeviceKind;
  zones: { name: string; leds: number }[];
  simulated: boolean;
}

export interface Snapshot {
  version: string;
  devices: DeviceInfo[];
  lighting: LightingState;
}

export interface HardwareReport {
  motherboard: string | null;
  graphics: { name: string; pci_id: string }[];
  usb: {
    vendor_id: number;
    product_id: number;
    usage_page: number;
    usage: number;
    interface: number;
    name: string;
    family: string | null;
  }[];
  problems: string[];
}
