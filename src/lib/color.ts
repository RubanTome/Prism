import type { Rgb } from "./types";

/** Fully saturated colour for a hue in turns. */
export function hueToRgb(turn: number): Rgb {
  const h = (((turn % 1) + 1) % 1) * 6;
  const channel = (offset: number) =>
    Math.round(Math.min(1, Math.max(0, Math.abs(((h + offset) % 6) - 3) - 1)) * 255);
  return [channel(0), channel(4), channel(2)];
}

/** Hue in turns and saturation from 0 to 1. */
export function toHueSaturation([r, g, b]: Rgb): { hue: number; saturation: number } {
  const max = Math.max(r, g, b);
  const delta = max - Math.min(r, g, b);
  if (delta === 0) return { hue: 0, saturation: 0 };
  let sector: number;
  if (max === r) sector = (g - b) / delta;
  else if (max === g) sector = (b - r) / delta + 2;
  else sector = (r - g) / delta + 4;
  return { hue: ((sector + 6) % 6) / 6, saturation: delta / max };
}

export function fromHueSaturation(hue: number, saturation: number): Rgb {
  return hueToRgb(hue).map((v) => Math.round(255 - (255 - v) * saturation)) as Rgb;
}

export const toHex = (c: Rgb) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");

export function fromHex(text: string): Rgb | null {
  const match = /^#?([0-9a-f]{6})$/i.exec(text.trim());
  if (!match) return null;
  const n = parseInt(match[1], 16);
  return [n >> 16, (n >> 8) & 255, n & 255];
}

export const css = (c: Rgb | undefined) => (c ? `rgb(${c[0]} ${c[1]} ${c[2]})` : "rgb(0 0 0)");
