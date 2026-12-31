// A small scene of light for each effect, drawn in the colours it would have.
import type { Effect, Rgb } from "./types";

export const WIDTH = 96;
export const HEIGHT = 68;
/** Middle of the subject: the name of the effect is written below it. */
const X = WIDTH / 2;
const Y = 27;
const TAU = Math.PI * 2;

type Canvas = CanvasRenderingContext2D;
type Tint = (turn: number) => Rgb;
type Stops = [at: number, color: string][];
/** `t` is in seconds. Each scene must look its best at 0, where it rests. */
type Scene = (c: Canvas, tint: Tint, t: number) => void;

const WHITE: Rgb = [255, 255, 255];
const NIGHT: Rgb = [9, 12, 19];
const mix = (a: Rgb, b: Rgb, k: number) => a.map((v, i) => v + (b[i] - v) * k) as Rgb;
const ink = ([r, g, b]: Rgb, alpha = 1) => `rgb(${Math.round(r)} ${Math.round(g)} ${Math.round(b)} / ${alpha})`;
const hot = (color: Rgb, k: number) => mix(color, WHITE, k);
const deep = (color: Rgb, k: number) => mix(color, NIGHT, k);
const fract = (v: number) => v - Math.floor(v);
const noise = (seed: number) => fract(Math.sin(seed * 12.989) * 43758.547);

/** Lifts colours that are too dark to draw with. */
function visible(color: Rgb): Rgb {
  const max = Math.max(...color);
  return max >= 110 ? color : max < 8 ? [110, 116, 128] : (color.map((v) => (v * 110) / max) as Rgb);
}

function fill<T extends CanvasGradient>(gradient: T, stops: Stops): T {
  for (const [at, color] of stops) gradient.addColorStop(at, color);
  return gradient;
}
const across = (c: Canvas, x0: number, y0: number, x1: number, y1: number, stops: Stops) => fill(c.createLinearGradient(x0, y0, x1, y1), stops);
const around = (c: Canvas, x: number, y: number, r: number, stops: Stops) => fill(c.createRadialGradient(x, y, 0, x, y, r), stops);
const range = <T>(n: number, make: (i: number) => T) => Array.from({ length: n }, (_, i) => make(i));
/** Stops that go through the colours of the effect. */
const colors = (tint: Tint, from: number, to: number, look: (color: Rgb) => string): Stops =>
  range(9, (i) => [i / 8, look(tint(from + ((to - from) * i) / 8))]);

function disc(c: Canvas, x: number, y: number, r: number, style: string | CanvasGradient) {
  c.fillStyle = style;
  c.beginPath();
  c.arc(x, y, Math.max(0, r), 0, TAU);
  c.fill();
}

/** Soft light around a point. A blur would look the same and cost far more. */
function glow(c: Canvas, x: number, y: number, r: number, color: Rgb, strength: number) {
  c.save();
  c.globalCompositeOperation = "lighter";
  disc(c, x, y, r, around(c, x, y, r, [
    [0, ink(color, strength)], [0.2, ink(color, strength * 0.62)], [0.45, ink(color, strength * 0.24)], [0.7, ink(color, strength * 0.07)], [1, ink(color, 0)],
  ]));
  c.restore();
}

/** Four thin rays, as a bright star shows in a lens. */
function sparkle(c: Canvas, x: number, y: number, r: number, color: Rgb, strength: number) {
  glow(c, x, y, r * 1.5, color, strength * 0.6);
  c.fillStyle = ink(hot(color, 0.75), strength);
  c.beginPath();
  for (let i = 0; i < 8; i++) {
    const [angle, length] = [(i * TAU) / 8, i % 2 ? r * 0.16 : r];
    c.lineTo(x + Math.sin(angle) * length, y - Math.cos(angle) * length);
  }
  c.fill();
}

/** A ball of light, steady above its reflection. */
const solid: Scene = (c, tint, t) => {
  const r = 16;
  const middle = tint(0.5);
  glow(c, X, Y, 46, middle, 0.6);
  c.save();
  c.translate(X, 54);
  c.scale(1, 0.2);
  glow(c, 0, 0, 34, middle, 0.95);
  c.restore();
  disc(c, X, Y, r, across(c, X - r, 0, X + r, 0, colors(tint, 0, 0.88, ink)));
  const [x, y] = [X - 5 * Math.cos(t * 1.4), Y - 6 - 1.5 * Math.sin(t * 1.4)];
  disc(c, X, Y, r, fill(c.createRadialGradient(x, y, 1, X, Y, r), [[0, "rgb(255 255 255 / 0.95)"], [0.3, "rgb(255 255 255 / 0.42)"], [0.65, "rgb(255 255 255 / 0)"], [0.82, "rgb(6 8 14 / 0)"], [1, "rgb(6 8 14 / 0.55)"]]));
  // Light that comes back from the floor.
  c.save();
  c.globalCompositeOperation = "lighter";
  disc(c, X, Y, r, fill(c.createRadialGradient(X, Y - 5, r - 1, X, Y - 2, r + 3), [[0, ink(middle, 0)], [1, ink(hot(middle, 0.35), 0.75)]]));
  c.restore();
};

/** Petals that open and close like a breath. */
const breathing: Scene = (c, tint, t) => {
  const breath = 0.5 + 0.5 * Math.cos((t * TAU) / 3.6);
  const size = 0.46 + 0.54 * breath;
  glow(c, X, Y, 24 + 24 * breath, tint(0.3), 0.25 + 0.35 * breath);
  c.save();
  c.globalCompositeOperation = "lighter";
  for (let i = 0; i < 8; i++) {
    const angle = (i * TAU) / 8 + breath * 0.8;
    const [x, y] = [X + Math.cos(angle) * 11 * size, Y + Math.sin(angle) * 11 * size];
    const color = tint(i / 8);
    disc(c, x, y, 11.5 * size, around(c, x, y, 11.5 * size, [[0, ink(color, 0.1)], [0.75, ink(color, 0.24)], [1, ink(hot(color, 0.25), 0.46)]]));
  }
  c.restore();
  glow(c, X, Y, 11 * size, hot(tint(0.3), 0.8), 0.7);
};

/** Three swells, one behind the other. */
const wave: Scene = (c, tint, t) => {
  glow(c, X, Y + 4, 52, tint(0.5), 0.3);
  const swells = [[19, 6, 0.075, 0.9, 2.4, 0.3], [26, 8, 0.062, -1.3, 0.6, 0.5], [35, 7, 0.07, 1.8, 4.2, 1]];
  for (const [middle, height, pace, speed, start, light] of swells) {
    const crest = new Path2D();
    for (let x = -2; x <= WIDTH + 2; x += 4) crest.lineTo(x, middle - height * Math.sin(x * pace + start - t * speed));
    const water = new Path2D(crest);
    water.lineTo(WIDTH + 2, HEIGHT);
    water.lineTo(-2, HEIGHT);
    c.fillStyle = across(c, 0, 0, WIDTH, 0, colors(tint, 0, 0.88, (color) => ink(deep(color, 0.72 - light * 0.32), 0.82)));
    c.fill(water);
    c.save();
    c.globalCompositeOperation = "lighter";
    for (const [width, alpha, white] of [[6, 0.13, 0], [3, 0.25, 0.1], [1.2, 0.95, 0.5]]) {
      c.lineWidth = width;
      c.strokeStyle = across(c, 0, 0, WIDTH, 0, colors(tint, 0, 0.88, (color) => ink(hot(color, white), alpha * (0.35 + light * 0.65))));
      c.stroke(crest);
    }
    c.restore();
  }
};

/** White light split by a prism. */
const spectrum: Scene = (c, tint, t) => {
  const [top, left, right, base] = [8, 27, 63, 40];
  const entry = [36.5, 25];
  const exit = [53, 23.5];
  c.save();
  c.globalCompositeOperation = "lighter";
  // The colours move outwards in the fan, as they do along the LEDs.
  const bands = 14;
  for (let i = 0; i < bands; i++) {
    const [from, to] = [14 + (i * 40) / bands, 14 + ((i + 1.25) * 40) / bands];
    const color = tint((i / bands) * 0.86 - t * 0.22);
    c.fillStyle = across(c, exit[0], 0, WIDTH, 0, [[0, ink(hot(color, 0.35), 0.95)], [0.4, ink(color, 0.85)], [1, ink(color, 0.3)]]);
    c.beginPath();
    c.moveTo(entry[0], entry[1]);
    c.lineTo(exit[0], exit[1] + (i / bands) * 5);
    c.lineTo(WIDTH + 2, from);
    c.lineTo(WIDTH + 2, to);
    c.lineTo(exit[0], exit[1] + ((i + 1) / bands) * 5);
    c.fill();
  }
  for (const [width, alpha] of [[6, 0.12], [3, 0.3], [1.3, 1]]) {
    c.lineWidth = width;
    c.strokeStyle = across(c, 0, 0, entry[0], 0, [[0, `rgb(255 255 255 / ${alpha * 0.25})`], [1, `rgb(255 255 255 / ${alpha})`]]);
    c.beginPath();
    c.moveTo(-2, 35);
    c.lineTo(entry[0], entry[1]);
    c.stroke();
  }
  c.restore();
  const glass = new Path2D();
  glass.moveTo((left + right) / 2, top);
  glass.lineTo(right, base);
  glass.lineTo(left, base);
  glass.closePath();
  c.fillStyle = across(c, left, top, right, base, [[0, "rgb(255 255 255 / 0.32)"], [0.5, "rgb(190 210 255 / 0.1)"], [1, "rgb(255 255 255 / 0.24)"]]);
  c.fill(glass);
  c.lineJoin = "round";
  c.lineWidth = 1.3;
  c.strokeStyle = across(c, left, top, right, base, [[0, "rgb(255 255 255 / 0.95)"], [1, "rgb(255 255 255 / 0.55)"]]);
  c.stroke(glass);
  glow(c, entry[0], entry[1], 9, WHITE, 0.8);
};

/** A bright head, its tail and the sparks it loses. */
const comet: Scene = (c, tint, t) => {
  for (let i = 0; i < 16; i++) {
    const x = fract(noise(i + 3) - t * (0.12 + 0.2 * noise(i + 50))) * 110 - 6;
    const y = noise(i + 90) * 50 + (x - X) * -0.12;
    disc(c, x, y, 0.35 + 0.45 * noise(i + 20), `rgb(255 255 255 / ${0.2 + 0.45 * noise(i + 70)})`);
  }
  const angle = -0.42;
  c.save();
  c.translate(70 + Math.sin(t * 1.7) * 1.6, 17 + Math.sin(t * 2.3) * 1.2);
  c.rotate(angle);
  c.globalCompositeOperation = "lighter";
  const length = 78;
  for (const [size, alpha, white, reach] of [[9, 0.15, 0, 1], [7, 0.2, 0, 0.95], [5, 0.34, 0.12, 0.86], [2.8, 0.9, 0.65, 0.6]]) {
    const sway = Math.sin(t * 5 + size) * 1.5;
    c.fillStyle = across(c, 0, 0, -length * reach, 0, range(7, (i) => [i / 6, ink(hot(tint(i / 8), white * (1 - i / 6)), alpha * (1 - i / 6) ** 1.25)]));
    c.beginPath();
    c.arc(0, 0, size, -Math.PI / 2, Math.PI / 2);
    c.quadraticCurveTo(-length * reach * 0.4, size * 0.9, -length * reach, sway);
    c.quadraticCurveTo(-length * reach * 0.4, -size * 0.9, 0, -size);
    c.fill();
  }
  for (let i = 0; i < 12; i++) {
    const life = fract(noise(i + 11) + t * (0.5 + 0.5 * noise(i + 31)));
    const spread = (noise(i + 61) - 0.5) * (8 + 22 * life);
    disc(c, -8 - life * 60, spread, 0.95 * (1 - life) + 0.25, ink(hot(tint(life * 0.7), 0.55), 0.95 * (1 - life)));
  }
  glow(c, 0, 0, 25, tint(0), 0.85);
  glow(c, 0, 0, 9, WHITE, 1);
  disc(c, 0, 0, 3.6, "#fff");
  c.restore();
};

/** A disc with a bite out of it: from one crossing of the two circles to the other, and back. */
const MOON = (() => {
  const [r, bite, apart, towards] = [9, 7.6, 5.2, -0.5];
  const outer = Math.acos((apart ** 2 + r ** 2 - bite ** 2) / (2 * apart * r));
  const inner = Math.acos((apart ** 2 + bite ** 2 - r ** 2) / (2 * apart * bite));
  const path = new Path2D();
  path.arc(76, 18, r, towards + outer, towards - outer + TAU);
  path.arc(76 + apart * Math.cos(towards), 18 + apart * Math.sin(towards), bite, towards + Math.PI + inner, towards + Math.PI - inner, true);
  return path;
})();

/** A clear night over the hills. */
const stars: Scene = (c, tint, t) => {
  glow(c, 30, 46, 58, tint(0.6), 0.42);
  for (let i = 0; i < 34; i++) {
    const twinkle = 0.55 + 0.45 * Math.sin(t * (1.5 + 2.5 * noise(i + 9)) + noise(i + 40) * TAU);
    disc(c, noise(i + 1) * WIDTH, noise(i + 200) * 46, 0.35 + 0.55 * noise(i + 77), ink(hot(tint(noise(i + 5)), 0.65), 0.25 + 0.7 * twinkle));
  }
  for (const [x, y, r, turn] of [[24, 17, 10, 0.1], [46, 31, 6, 0.45], [58, 11, 5, 0.75], [10, 33, 4.5, 0.3]]) {
    const shine = 0.62 + 0.38 * Math.cos(t * (1.6 + turn * 2) + turn * 2);
    sparkle(c, x, y, r * (0.7 + 0.3 * shine), tint(turn), shine);
  }
  const moon = tint(0.9);
  glow(c, 76, 18, 24, moon, 0.6);
  c.fillStyle = across(c, 68, 10, 84, 28, [[0, ink(hot(moon, 0.9))], [1, ink(hot(moon, 0.45))]]);
  c.fill(MOON);
  for (const [base, height, start, shade] of [[46, 4.5, 0.5, 0.72], [51, 5, 3.4, 0.9]]) {
    c.fillStyle = ink(deep(tint(0.6), shade));
    c.beginPath();
    c.moveTo(0, HEIGHT);
    for (let x = 0; x <= WIDTH; x += 3) c.lineTo(x, base - height * Math.sin(x * 0.055 + start) - 1.4 * Math.sin(x * 0.16 + start));
    c.lineTo(WIDTH, HEIGHT);
    c.fill();
  }
};

/** A flash of lightning. About one per second: faster ones can harm. */
const strobe: Scene = (c, tint, t) => {
  const since = fract(t / 1.1);
  const flash = Math.exp(-since * 5);
  const color = tint(Math.floor(t / 1.1) / 7);
  glow(c, X, Y, 60, color, 0.2 + 0.6 * flash);
  c.save();
  c.translate(X, Y);
  c.save();
  c.globalCompositeOperation = "lighter";
  for (let i = 0; i < 14; i++) {
    const [angle, near] = [(i * TAU) / 14 + 0.2, 23 + 9 * since + (i % 2) * 3];
    const far = near + (i % 2 ? 9 : 17);
    const [dx, dy] = [Math.cos(angle), Math.sin(angle)];
    c.strokeStyle = across(c, dx * near, dy * near, dx * far, dy * far, [[0, ink(hot(color, 0.5), 0.1 + 0.85 * flash)], [1, ink(color, 0)]]);
    c.lineWidth = i % 2 ? 1 : 1.6;
    c.beginPath();
    c.moveTo(dx * near, dy * near);
    c.lineTo(dx * far, dy * far);
    c.stroke();
  }
  c.restore();
  const bolt = new Path2D("M4.500 -20 L-11 3.500 L-1.800 3.500 L-5.500 20 L11.500 -5 L2 -5 Z");
  c.lineJoin = "round";
  for (const [width, alpha] of [[8, 0.12], [4.5, 0.22]]) {
    c.lineWidth = width;
    c.strokeStyle = ink(color, alpha * (0.5 + flash));
    c.stroke(bolt);
  }
  c.fillStyle = across(c, 0, -20, 0, 20, [[0, ink(hot(color, 0.25 + 0.75 * flash))], [0.55, ink(hot(color, 0.1 + 0.6 * flash))], [1, ink(deep(color, 0.3 - 0.3 * flash))]]);
  c.fill(bolt);
  c.lineWidth = 1.2;
  c.strokeStyle = ink(hot(color, 0.7), 0.5 + 0.5 * flash);
  c.stroke(bolt);
  c.restore();
};

/** The wheel of colours turns; the ball inside shows the one it has reached. */
const cycle: Scene = (c, tint, t) => {
  const turn = t * 0.16;
  const now = tint(turn);
  glow(c, X, Y, 48, now, 0.55);
  c.lineWidth = 6.5;
  c.strokeStyle = fill(c.createConicGradient(-Math.PI / 2 - turn * TAU, X, Y), range(25, (i) => [i / 24, ink(tint(i / 24))]));
  c.beginPath();
  c.arc(X, Y, 18, 0, TAU);
  c.stroke();
  c.lineWidth = 0.8;
  c.strokeStyle = "rgb(255 255 255 / 0.42)";
  c.beginPath();
  c.arc(X, Y, 21, 0, TAU);
  c.stroke();
  disc(c, X, Y, 9.5, fill(c.createRadialGradient(X - 3, Y - 4, 0.5, X, Y, 9.5), [[0, ink(hot(now, 0.9))], [0.4, ink(hot(now, 0.25))], [0.8, ink(now)], [1, ink(deep(now, 0.3))]]));
  disc(c, X, Y - 18, 4.6, "rgb(6 8 14 / 0.5)");
  disc(c, X, Y - 18, 3.6, "#fff");
  disc(c, X, Y - 18, 2.1, ink(now));
};

const fire: Scene = (c, tint, t) => {
  const base = 47;
  glow(c, X, 34, 50, tint(0.1), 0.75);
  const flame = (x: number, width: number, height: number, seed: number, bottom: string, middle: string, tip: string) => {
    const lean = 2.6 * Math.sin(t * 5.1 + seed) + 1.3 * Math.sin(t * 9.7 + seed * 2);
    const top = base - height * (1 + 0.07 * Math.sin(t * 7.3 + seed * 3));
    c.fillStyle = across(c, 0, base, 0, top, [[0, bottom], [0.5, middle], [1, tip]]);
    c.beginPath();
    c.moveTo(x, base);
    c.bezierCurveTo(x - width * 1.15, base, x - width * 1.1, base - height * 0.42, x - width * 0.35, base - height * 0.62);
    c.quadraticCurveTo(x - width * 0.05 + lean * 0.4, base - height * 0.76, x + lean, top);
    c.quadraticCurveTo(x + width * 0.45 + lean * 0.5, base - height * 0.72, x + width * 0.72, base - height * 0.5);
    c.bezierCurveTo(x + width * 1.2, base - height * 0.25, x + width * 0.95, base, x, base);
    c.fill();
  };
  const [red, orange, gold] = [tint(0), tint(0.25), tint(0.5)];
  // Light adds up, so the heart of the fire is the brightest.
  c.save();
  c.globalCompositeOperation = "lighter";
  flame(X, 23, 47, 0.4, ink(red, 0.12), ink(red, 0.16), ink(red, 0));
  flame(X - 13, 7, 24, 1, ink(red, 0.7), ink(red, 0.55), ink(red, 0));
  flame(X + 13, 7, 20, 4, ink(red, 0.7), ink(red, 0.55), ink(red, 0));
  flame(X - 6, 9, 34, 5, ink(red, 0.7), ink(red, 0.6), ink(red, 0));
  flame(X + 7, 9, 31, 2.5, ink(red, 0.7), ink(red, 0.6), ink(red, 0));
  flame(X, 14, 44, 0, ink(orange, 0.75), ink(red, 0.8), ink(red, 0.15));
  flame(X, 10, 32, 2, ink(orange, 0.6), ink(orange, 0.7), ink(orange, 0.1));
  flame(X, 6.5, 21, 3, ink(hot(gold, 0.45), 0.9), ink(gold, 0.8), ink(gold, 0.1));
  glow(c, X, base - 6, 13, hot(gold, 0.6), 0.75);
  c.restore();
  for (let i = 0; i < 11; i++) {
    const life = fract(noise(i + 8) + t * (0.35 + 0.3 * noise(i + 28)));
    const x = X + (noise(i + 48) - 0.5) * 48 + 3 * Math.sin(t * 2 + i);
    disc(c, x, base - 6 - life * 42, 0.4 + 0.8 * (1 - life), ink(hot(gold, 0.35), Math.sin(life * Math.PI)));
  }
};

/** A loudspeaker that pushes rings of light away on every beat. */
const musicPulse: Scene = (c, tint, t) => {
  const beats = t * 1.7;
  const kick = Math.exp(-fract(beats) * 4.5);
  const color = tint(beats / 9);
  glow(c, X, Y, 50, color, 0.22 + 0.45 * kick);
  c.save();
  c.globalCompositeOperation = "lighter";
  for (let i = 0; i < 3; i++) {
    const away = (fract(beats) + i) / 3;
    c.lineWidth = 2.6 * (1 - away) + 0.5;
    c.strokeStyle = ink(hot(tint((Math.floor(beats) - i) / 9), 0.2), 0.95 * (1 - away) ** 1.3);
    c.beginPath();
    c.arc(X, Y, 19 + away * 30, 0, TAU);
    c.stroke();
  }
  c.restore();
  disc(c, X, Y, 17.5, across(c, 0, Y - 17, 0, Y + 17, [[0, "#4a5468"], [1, "#161b26"]]));
  disc(c, X, Y, 15, "#07090e");
  const cone = 13.6 + 0.8 * kick;
  disc(c, X, Y, cone, around(c, X, Y, cone, [[0, ink(deep(color, 0.25))], [0.5, ink(deep(color, 0.72 - 0.35 * kick))], [0.86, ink(deep(color, 0.86))], [1, ink(hot(color, 0.15), 0.9)]]));
  const cap = 5.2 + 1.3 * kick;
  disc(c, X, Y, cap, fill(c.createRadialGradient(X - 1.6, Y - 2, 0.3, X, Y, cap), [[0, "#fff"], [0.5, ink(hot(color, 0.35 + 0.3 * kick))], [1, ink(color)]]));
  glow(c, X, Y, 15, color, 0.7 * kick);
};

/** Blocks that jump with the low notes on one end and the high ones on the other. */
const musicSpectrum: Scene = (c, tint, t) => {
  const usualHeight = [6, 9, 10, 7, 5, 8, 6, 4, 5, 3];
  const [bar, gap, block, floor] = [6, 2.4, 3.1, 43];
  const start = (WIDTH - usualHeight.length * (bar + gap) + gap) / 2;
  glow(c, X, 34, 52, tint(0.4), 0.34);
  usualHeight.forEach((usually, i) => {
    const jump = Math.sin(t * (6 + 3 * noise(i + 4))) * 0.32 + Math.sin(t * (11 + 4 * noise(i + 14))) * 0.18;
    const blocks = Math.min(11, Math.max(1, usually * (1 + jump)));
    const color = tint(i / 11);
    const x = start + i * (bar + gap);
    for (let row = 0; row < 11; row++) {
      const lit = Math.min(1, Math.max(0, blocks - row));
      c.fillStyle = "rgb(255 255 255 / 0.045)";
      c.fillRect(x, floor - (row + 1) * block, bar, block - 0.9);
      if (!lit) continue;
      c.fillStyle = ink(hot(color, 0.55 * (row / blocks) ** 3), lit);
      c.fillRect(x, floor - (row + 1) * block, bar, block - 0.9);
      c.fillStyle = ink(color, lit * 0.26 * Math.max(0, 1 - row / 5));
      c.fillRect(x, floor + 1.6 + row * block, bar, block - 0.9);
    }
    c.fillStyle = ink(hot(color, 0.8));
    c.fillRect(x, floor - Math.min(11.6, Math.ceil(blocks) + 0.75) * block, bar, 1.2);
  });
};

/** The needle and the lamps of a volume meter. */
const musicMeter: Scene = (c, tint, t) => {
  const [y, r, lamps] = [45, 32, 17];
  const level = Math.min(1, Math.max(0.08, 0.7 + 0.17 * Math.sin(t * 4.3) + 0.12 * Math.sin(t * 9.1)));
  const angle = (at: number) => Math.PI * (1.11 + 0.78 * at);
  const tip = tint(level * 0.88);
  glow(c, X, y - 12, 48, tip, 0.42);
  c.lineCap = "round";
  for (let i = 0; i < lamps; i++) {
    const at = i / (lamps - 1);
    const lit = Math.min(1, Math.max(0, (level - at) * 16 + 0.5));
    const [dx, dy] = [Math.cos(angle(at)), Math.sin(angle(at))];
    const color = tint(at * 0.88);
    const lamp = (width: number, style: string) => {
      c.lineWidth = width;
      c.strokeStyle = style;
      c.beginPath();
      c.moveTo(X + dx * (r - 3.5), y + dy * (r - 3.5));
      c.lineTo(X + dx * (r + 4), y + dy * (r + 4));
      c.stroke();
    };
    lamp(3, "rgb(255 255 255 / 0.1)");
    if (!lit) continue;
    lamp(6, ink(color, 0.22 * lit));
    lamp(3, ink(hot(color, 0.18 + 0.3 * at), lit));
  }
  c.lineWidth = 0.7;
  c.strokeStyle = "rgb(255 255 255 / 0.3)";
  c.beginPath();
  c.arc(X, y, r - 8, angle(0), angle(1));
  c.stroke();
  const [dx, dy] = [Math.cos(angle(level)), Math.sin(angle(level))];
  c.fillStyle = "#fff";
  c.beginPath();
  c.moveTo(X - dy * 1.5, y + dx * 1.5);
  c.lineTo(X + dx * (r - 6), y + dy * (r - 6));
  c.lineTo(X + dy * 1.5, y - dx * 1.5);
  c.fill();
  glow(c, X, y, 12, tip, 0.8);
  disc(c, X, y, 4, around(c, X - 1, y - 1.5, 5, [[0, "#fff"], [1, ink(hot(tip, 0.3))]]));
};

const scenes: Record<Effect, Scene> = { static: solid, breathing, wave, spectrum, comet, stars, strobe, cycle, fire, musicPulse, musicSpectrum, musicMeter };

/** Draws the scene of an effect over the whole canvas. */
export function paint(c: Canvas, effect: Effect, tint: Tint, t: number) {
  const seen: Tint = (turn) => visible(tint(turn));
  c.save();
  c.scale(c.canvas.width / WIDTH, c.canvas.height / HEIGHT);
  c.fillStyle = across(c, 0, 0, 0, HEIGHT, [[0, ink(mix(NIGHT, seen(0.5), 0.1))], [1, ink(NIGHT)]]);
  c.fillRect(0, 0, WIDTH, HEIGHT);
  c.save();
  scenes[effect](c, seen, t);
  c.restore();
  // Keeps the name of the effect easy to read.
  c.fillStyle = across(c, 0, 40, 0, HEIGHT, [[0, ink(NIGHT, 0)], [0.45, ink(NIGHT, 0.66)], [1, ink(NIGHT, 0.92)]]);
  c.fillRect(0, 40, WIDTH, HEIGHT - 40);
  c.restore();
}
