import { hueToRgb } from "./color";
import type { Effect, Lighting, Rgb, Source } from "./types";

/** In the order of the picker: three per row, music last. */
export const effects: Effect[] = [
  "static", "breathing", "wave",
  "spectrum", "comet", "stars",
  "strobe", "cycle", "fire",
  "musicPulse", "musicSpectrum", "musicMeter",
];
/** Where the colours of an effect come from until the user picks something else. */
export const usual: Partial<Record<Effect, Source>> = {
  cycle: "rainbow",
  spectrum: "rainbow",
  musicPulse: "rainbow",
  musicSpectrum: "rainbow",
};

const EMBERS: Rgb[] = [[255, 24, 0], [255, 70, 0], [255, 130, 10], [255, 70, 0]];

function blend(colors: Rgb[], turn: number): Rgb {
  const at = (((turn % 1) + 1) % 1) * colors.length;
  const i = Math.floor(at) % colors.length;
  const next = colors[(i + 1) % colors.length];
  return colors[i].map((v, c) => v + (next[c] - v) * (at % 1)) as Rgb;
}

/** Colour of a lighting at `turn`, which wraps around. Mirrors `Lighting::tint` in effect.rs. */
export function tint({ effect, source, palette, color }: Pick<Lighting, "effect" | "source" | "palette" | "color">, turn: number): Rgb {
  if (!source && effect === "fire") return blend(EMBERS, turn);
  const from = source ?? usual[effect] ?? "single";
  if (from === "rainbow") return hueToRgb(turn);
  return from === "palette" && palette.length ? blend(palette, turn) : color;
}
