// Mirrors the types serialised by prism-core and src-tauri.

export type Rgb = [number, number, number];
export type Effect =
  | "static"
  | "breathing"
  | "strobe"
  | "cycle"
  | "spectrum"
  | "wave"
  | "comet"
  | "stars"
  | "fire"
  | "musicPulse"
  | "musicSpectrum"
  | "musicMeter";
export type Source = "single" | "rainbow" | "palette";
export type DeviceKind = "motherboard" | "memory" | "gpu" | "cooler" | "case" | "keyboard" | "mousepad" | "monitor" | "other";
export type ColorOrder = "rgb" | "rbg" | "grb" | "gbr" | "brg" | "bgr";
export type Frame = Record<string, Rgb[]>;

export interface Lighting {
  effect: Effect;
  color: Rgb;
  /** Null keeps the usual colours of the effect. */
  source: Source | null;
  palette: Rgb[];
  brightness: number;
  speed: number;
}

export interface CustomMode {
  name: string;
  lighting: Lighting;
}

export interface LightingState {
  power: boolean;
  shared: Lighting;
  overrides: Record<string, Lighting>;
  /** Ids of the devices that stay dark while the others shine. */
  off: string[];
  led_counts: Record<string, number>;
  color_orders: Record<string, ColorOrder>;
  /** Extra milliseconds before a device shows a colour. */
  delays: Record<string, number>;
  /** Percentage of red, green and blue a device keeps. */
  balances: Record<string, Rgb>;
  modes: CustomMode[];
}

export interface DeviceInfo {
  id: string;
  name: string;
  kind: DeviceKind;
  zones: { name: string; leds: number }[];
  /** Set when the user must say how many LEDs are plugged in. */
  max_leds: number | null;
  simulated: boolean;
}

export interface Snapshot {
  version: string;
  devices: DeviceInfo[];
  lighting: LightingState;
}

/** Mirrors crates/prism-core/src/screen.rs. */
export type Reading = "temperature" | "clock" | "usage" | "fan" | "pump" | "memoryClock" | "memoryUsage" | "power" | "threads" | "name";
export type ScreenContent = "readings" | "picture" | "mascot" | "cycle";

export interface ScreenInfo {
  /** Id of the device that carries the screen. */
  id: string;
  width: number;
  height: number;
  round: boolean;
  /** The readings each built-in look can show. */
  looks: Reading[][];
  tinted: boolean;
  contents: ScreenContent[];
  can_turn_off: boolean;
  /** The furthest place for readings over a picture, or null when the screen cannot write them. */
  readings_on_picture: [number, number] | null;
  max_frames: number;
  /** Longest time each reading or each content can stay. */
  max_seconds: number;
  /** Quarter turns of the picture that keep its shape. */
  turns: number[];
  /** Longest time of an upload, in seconds. */
  times: { picture: number; animation: number; frame: number };
}

export interface ScreenState {
  on: boolean;
  content: ScreenContent;
  look: number;
  readings: Reading[];
  /** Time each reading or each content stays. */
  seconds: number;
  color: Rgb;
  turn: number;
  cycle: ScreenContent[];
  /** Draws the readings over the picture. */
  over_picture: boolean;
  /** Where the readings start over the picture, from the top left. */
  place: [number, number];
}

export interface ScreenStatus {
  info: ScreenInfo;
  state: ScreenState;
  /** False until the user changes something: Prism then leaves the screen alone. */
  configured: boolean;
  /** `number` changes with each picture. */
  picture: { frames: number; delay: number; sent: boolean; number: number } | null;
  /** How much of the picture is sent, from 0 to 1. */
  progress: number | null;
  error: string | null;
  readings: Partial<Record<Reading, number>>;
}

/** Mirrors src-tauri/src/update.rs. */
export interface UpdateStatus {
  step: "unknown" | "checking" | "upToDate" | "available" | "downloading" | "installing";
  /** The version that can be installed. */
  version: string | null;
  /** How much is downloaded, in percent. */
  progress: number;
  problem: "check" | "install" | null;
}

/** Mirrors src-tauri/src/home/mod.rs. */
export interface HomeStatus {
  enabled: boolean;
  host: string;
  port: number;
  username: string;
  has_password: boolean;
  status: "off" | "connecting" | "connected" | "unreachable" | "refused";
}

export interface HomeForm {
  enabled: boolean;
  host: string;
  port: number;
  username: string;
  /** Null keeps the saved one. */
  password: string | null;
}

export interface HardwareReport {
  motherboard: string | null;
  graphics: { name: string; pci_id: string }[];
  memory: { maker: string; part: string; family: string | null; supported: boolean }[];
  /** What the lights of the memory still need, when a driver exists for them. */
  memory_access: "driverMissing" | "adminNeeded" | "ready" | null;
  usb: {
    vendor_id: number;
    product_id: number;
    usage_page: number;
    usage: number;
    interface: number;
    name: string;
    family: string | null;
    supported: boolean;
  }[];
  drivers: string[];
  conflicts: string[];
  problems: string[];
}
