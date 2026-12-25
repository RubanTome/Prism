import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { DeviceInfo, Frame, HardwareReport, HomeForm, HomeStatus, LightingState, Snapshot, UpdateStatus } from "./types";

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
  update(): Promise<UpdateStatus>;
  checkUpdate(): Promise<void>;
  /** Downloads the update, then closes Prism to install it. */
  installUpdate(): Promise<void>;
  onUpdateChanged(handler: (status: UpdateStatus) => void): void;
  home(): Promise<HomeStatus>;
  /** Saves how to reach Home Assistant, then connects or disconnects. */
  setHome(form: HomeForm): Promise<void>;
  onHomeChanged(handler: (status: HomeStatus) => void): void;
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
  update: () => invoke("get_update"),
  checkUpdate: () => invoke("check_update"),
  installUpdate: () => invoke("install_update"),
  onUpdateChanged: (handler) => {
    void listen<UpdateStatus>("update-changed", (event) => handler(event.payload));
  },
  home: () => invoke("get_home"),
  setHome: (form) => invoke("set_home", { form }),
  onHomeChanged: (handler) => {
    void listen<HomeStatus>("home-changed", (event) => handler(event.payload));
  },
  window: (action) => void getCurrentWindow()[action](),
};

/** The Rust side, or a stand-in when the interface runs alone in a browser. */
export async function connect(): Promise<Backend> {
  if (import.meta.env.DEV && !isTauri()) return (await import("./mock")).mock;
  return tauri;
}
