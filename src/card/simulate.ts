// Mirrors crates/prism-core/src/effect.rs. The card cannot see the LEDs, so it
// plays the same effects by itself. Sound is made up.
import { hueToRgb } from "../lib/color";
import { usual } from "../lib/effects";
import type { Lighting, Rgb } from "../lib/types";

const TAU = Math.PI * 2;
const EMBERS: Rgb[] = [[255, 24, 0], [255, 70, 0], [255, 130, 10], [255, 70, 0]];

const wrap = (v: number) => ((v % 1) + 1) % 1;
const noise = (seed: number) => wrap(Math.sin(seed * 12.989) * 43758.547);
const smooth = (f: number) => f * f * (3 - 2 * f);

function blend(colors: Rgb[], turn: number): Rgb {
  const at = wrap(turn) * colors.length;
  const i = Math.floor(at) % colors.length;
  const next = colors[(i + 1) % colors.length];
  return colors[i].map((v, c) => v + (next[c] - v) * (at % 1)) as Rgb;
}

/** Smooth noise along `position` that changes with `time`. */
function ripple(position: number, time: number) {
  const [x, y] = [Math.floor(position), Math.floor(time)];
  const [fx, fy] = [smooth(position - x), smooth(time - y)];
  const row = (dy: number) => {
    const [a, b] = [noise(x + (y + dy) * 57), noise(x + 1 + (y + dy) * 57)];
    return a + (b - a) * fx;
  };
  return row(0) + (row(1) - row(0)) * fy;
}

function tint({ effect, source, palette, color }: Lighting, turn: number): Rgb {
  if (!source && effect === "fire") return blend(EMBERS, turn);
  const from = source ?? usual[effect] ?? "single";
  if (from === "rainbow") return hueToRgb(turn);
  return from === "palette" && palette.length ? blend(palette, turn) : color;
}

/** One plain colour per cycle, for effects that change colour while dark. */
function tintOfCycle(light: Lighting, cycle: number): Rgb {
  const { source, palette } = light;
  return source === "palette" && palette.length ? palette[cycle % palette.length] : tint(light, cycle / 7);
}

/** Cycles per second. */
export function frequency({ effect, speed }: Lighting) {
  const base = 0.04 + speed * 0.6;
  return effect === "strobe" ? base * 4 : effect === "comet" ? base * 1.5 : base;
}

/** Colour at `position`, from 0 to 1 along the device, for a `phase` in cycles. */
export function sample(light: Lighting, phase: number, position: number): Rgb {
  const cycle = Math.floor(phase);
  const progress = phase - cycle;
  let color: Rgb;
  let level = 1;
  switch (light.effect) {
    case "static":
      color = tint(light, position);
      break;
    case "breathing":
      color = tintOfCycle(light, cycle);
      level = 0.53 - 0.47 * Math.cos(progress * TAU);
      break;
    case "strobe":
      color = tintOfCycle(light, cycle);
      level = progress < 0.3 ? 1 : 0;
      break;
    case "cycle":
      color = tint(light, phase);
      break;
    case "spectrum":
      color = tint(light, position - progress);
      break;
    case "wave":
      color = tint(light, position);
      level = 0.1 + 0.9 * (0.5 + 0.5 * Math.cos((position - progress) * TAU)) ** 2;
      break;
    case "comet":
      color = tintOfCycle(light, Math.max(0, Math.floor(phase - position)));
      level = (1 - wrap(progress - position)) ** 5;
      break;
    case "stars": {
      const own = noise(position * 977);
      const life = phase * 2 + own * 16;
      const star = noise(own * 613 + Math.floor(life));
      color = tint(light, star * 5);
      level = 0.04 + (star > 0.45 ? 0.96 * Math.sin((life % 1) * Math.PI) ** 3 : 0);
      break;
    }
    case "fire": {
      const flame = ripple(position * 5, phase * 6) * 0.6 + ripple(position * 13 + 40, phase * 11) * 0.4;
      color = tint(light, flame * 0.5);
      level = 0.15 + 0.85 * flame * flame;
      break;
    }
    case "musicPulse":
      color = tint(light, phase);
      level = 0.04 + 0.96 * (1 - wrap(phase * 5)) ** 2;
      break;
    case "musicSpectrum":
      color = tint(light, position);
      level = 0.03 + 0.97 * (ripple(position * 9, phase * 16) * (1.1 - position * 0.6)) ** 2;
      break;
    case "musicMeter":
      color = tint(light, position);
      level = 0.03 + 0.97 * Math.min(1, Math.max(0, (0.25 + 0.6 * ripple(3, phase * 14) - position) * 10));
      break;
  }
  return color.map((v) => Math.round(v * level * light.brightness)) as Rgb;
}
