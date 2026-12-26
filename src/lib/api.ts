import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { DeviceInfo, Frame, HardwareReport, HomeForm, HomeStatus, LightingState, ScreenState, ScreenStatus, Snapshot, UpdateStatus } from "./types";

export interface Backend {
  snapshot(): Promise<Snapshot>;
  setLighting(lighting: LightingState): Promise<void>;
  /** Waits for colours newer than `seen`. Null means nothing changed for a while. */
  frame(seen: number): Promise<[number, Frame] | null>;
  scan(): Promise<HardwareReport>;
  /** Closes every device and searches again. */
  detect(): Promise<DeviceInfo[]>;
  /** Restarts Prism with the memory lights. Rejects when the user refuses. */
  enableMemory(): Promise<void>;
  onLightingChanged(handler: (lighting: LightingState) => void): void;
  /** Prism found devices by itself, after a start with Windows. */
  onDevicesChanged(handler: () => void): void;
  update(): Promise<UpdateStatus>;
  checkUpdate(): Promise<void>;
  /** Downloads the update, then closes Prism to install it. */
  installUpdate(): Promise<void>;
  onUpdateChanged(handler: (status: UpdateStatus) => void): void;
  /** Whether Prism starts with Windows, in the tray. */
  startup(): Promise<boolean>;
  setStartup(on: boolean): Promise<void>;
  home(): Promise<HomeStatus>;
  /** Saves how to reach Home Assistant, then connects or disconnects. */
  setHome(form: HomeForm): Promise<void>;
  onHomeChanged(handler: (status: HomeStatus) => void): void;
  screens(): Promise<ScreenStatus[]>;
  setScreen(id: string, state: ScreenState): Promise<void>;
  /** The bytes of a file the user chooses, empty when they change their mind. */
  pickPicture(): Promise<ArrayBuffer>;
  /** Keeps and sends a picture: RGB565 frames in a row, upright, then turned by quarters. */
  setScreenPicture(id: string, delay: number, turn: number, pixels: Uint8Array): Promise<void>;
  /** Sends the last picture again, after a failure. */
  sendScreenPicture(id: string): Promise<void>;
  /** Drops the picture, and stops sending it. */
  forgetScreenPicture(id: string): Promise<void>;
  /** Empty when there is none. */
  screenPicture(id: string): Promise<ArrayBuffer>;
  onScreenChanged(handler: (status: ScreenStatus) => void): void;
  window(action: "minimize" | "toggleMaximize" | "close"): void;
}

const tauri: Backend = {
  snapshot: () => invoke("get_snapshot"),
  setLighting: (lighting) => invoke("set_lighting", { lighting }),
  frame: (seen) => invoke("get_frame", { seen }),
  scan: () => invoke("scan_hardware"),
  detect: () => invoke("detect_devices"),
  enableMemory: () => invoke("enable_memory"),
  onLightingChanged: (handler) => {
    void listen<LightingState>("lighting-changed", (event) => handler(event.payload));
  },
  onDevicesChanged: (handler) => {
    void listen("devices-changed", () => handler());
  },
  update: () => invoke("get_update"),
  checkUpdate: () => invoke("check_update"),
  installUpdate: () => invoke("install_update"),
  onUpdateChanged: (handler) => {
    void listen<UpdateStatus>("update-changed", (event) => handler(event.payload));
  },
  startup: () => invoke("get_startup"),
  setStartup: (on) => invoke("set_startup", { on }),
  home: () => invoke("get_home"),
  setHome: (form) => invoke("set_home", { form }),
  onHomeChanged: (handler) => {
    void listen<HomeStatus>("home-changed", (event) => handler(event.payload));
  },
  screens: () => invoke("get_screens"),
  setScreen: (id, state) => invoke("set_screen", { id, state }),
  pickPicture: () => invoke("pick_picture"),
  setScreenPicture: (screen, delay, turn, pixels) =>
    invoke("set_screen_picture", pixels, { headers: { screen, delay: String(delay), turn: String(turn) } }),
  sendScreenPicture: (id) => invoke("send_screen_picture", { id }),
  forgetScreenPicture: (id) => invoke("forget_screen_picture", { id }),
  screenPicture: (id) => invoke("get_screen_picture", { id }),
  onScreenChanged: (handler) => {
    void listen<ScreenStatus>("screen-changed", (event) => handler(event.payload));
  },
  window: (action) => void getCurrentWindow()[action](),
};

/** The Rust side, or a stand-in when the interface runs alone in a browser. */
export async function connect(): Promise<Backend> {
  if (import.meta.env.DEV && !isTauri()) return (await import("./mock")).mock;
  return tauri;
}
