import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { DeviceInfo, Frame, HardwareReport, LightingState, Snapshot } from "./types";

export interface Backend {
  snapshot(): Promise<Snapshot>;
  setLighting(lighting: LightingState): Promise<void>;
  frame(): Promise<Frame>;
  scan(): Promise<HardwareReport>;
  /** Closes every device and searches again. */
  detect(): Promise<DeviceInfo[]>;
  /** Both reject when Windows or the user refuses. */
  restartAsAdmin(): Promise<void>;
  openPawnioPage(): Promise<void>;
  onLightingChanged(handler: (lighting: LightingState) => void): void;
  window(action: "minimize" | "toggleMaximize" | "close"): void;
}

const tauri: Backend = {
  snapshot: () => invoke("get_snapshot"),
  setLighting: (lighting) => invoke("set_lighting", { lighting }),
  frame: () => invoke("get_frame"),
  scan: () => invoke("scan_hardware"),
  detect: () => invoke("detect_devices"),
  restartAsAdmin: () => invoke("restart_as_admin"),
  openPawnioPage: () => invoke("open_pawnio_page"),
  onLightingChanged: (handler) => {
    void listen<LightingState>("lighting-changed", (event) => handler(event.payload));
  },
  window: (action) => void getCurrentWindow()[action](),
};

/** The Rust side, or a stand-in when the interface runs alone in a browser. */
export async function connect(): Promise<Backend> {
  if (import.meta.env.DEV && !isTauri()) return (await import("./mock")).mock;
  return tauri;
}
