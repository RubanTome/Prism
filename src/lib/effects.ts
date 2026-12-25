import type { Effect, Source } from "./types";

// Each effect is drawn as a short LED strip: how high each LED shines, from 0 to 1.
const strip = (level: (i: number) => number) => Array.from({ length: 9 }, (_, i) => level(i));
export const effects: { id: Effect; bars: number[] }[] = [
  { id: "static", bars: strip(() => 0.62) },
  { id: "breathing", bars: strip((i) => 0.18 + 0.72 * Math.sin(((i + 0.5) / 9) * Math.PI) ** 2) },
  { id: "wave", bars: strip((i) => 0.5 + 0.42 * Math.sin((i / 9) * Math.PI * 4)) },
  { id: "spectrum", bars: strip(() => 0.62) },
  { id: "comet", bars: strip((i) => (i > 7 ? 0 : (i / 7) ** 2)) },
  { id: "stars", bars: [0, 0.55, 0, 0, 0.95, 0, 0.35, 0, 0.7] },
  { id: "strobe", bars: strip((i) => (i % 2 ? 0 : 0.95)) },
  { id: "cycle", bars: strip(() => 0.95) },
  { id: "fire", bars: [0.45, 0.8, 0.55, 1, 0.7, 0.9, 0.5, 0.75, 0.4] },
  { id: "musicPulse", bars: [0, 0.15, 0.4, 0.75, 1, 0.75, 0.4, 0.15, 0] },
  { id: "musicSpectrum", bars: [0.9, 1, 0.65, 0.8, 0.45, 0.6, 0.35, 0.5, 0.2] },
  { id: "musicMeter", bars: strip((i) => (i < 6 ? 0.2 + i * 0.14 : 0)) },
];
/** Where the colours of an effect come from until the user picks something else. */
export const usual: Partial<Record<Effect, Source>> = {
  cycle: "rainbow",
  spectrum: "rainbow",
  musicPulse: "rainbow",
  musicSpectrum: "rainbow",
};
