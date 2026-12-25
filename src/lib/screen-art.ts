// Pictures of the small screens: how they are prepared, and what is drawn in
// the window for the looks that the screens draw by themselves.
import { css } from "./color";
import { t } from "./i18n";
import type { Reading, Rgb, ScreenContent, ScreenInfo, ScreenStatus } from "./types";

type Pen = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

/** The screens take 16 bits for each pixel, low byte first. */
export function toPixels(pen: Pen, { width, height }: ScreenInfo, into: Uint8Array, at: number) {
  const { data } = pen.getImageData(0, 0, width, height);
  for (let i = 0; i < data.length; i += 4, at += 2) {
    const value = ((data[i] >> 3) << 11) | ((data[i + 1] >> 2) << 5) | (data[i + 2] >> 3);
    into[at] = value & 255;
    into[at + 1] = value >> 8;
  }
}

export function fromPixels(pen: Pen, { width, height }: ScreenInfo, pixels: Uint8Array, frame: number) {
  const image = new ImageData(width, height);
  let at = frame * width * height * 2;
  for (let i = 0; i < image.data.length; i += 4, at += 2) {
    const value = pixels[at] | (pixels[at + 1] << 8);
    image.data[i] = ((value >> 11) * 255) / 31;
    image.data[i + 1] = (((value >> 5) & 63) * 255) / 63;
    image.data[i + 2] = ((value & 31) * 255) / 31;
    image.data[i + 3] = 255;
  }
  pen.putImageData(image, 0, 0);
}

/** What the user is preparing. Moves are in pixels of the screen. */
export interface Draft {
  zoom: number;
  x: number;
  y: number;
  text: string;
  textColor: Rgb;
  font: string;
  /** Height of the letters, and where their middle is, as parts of the screen. */
  textSize: number;
  textPlace: [number, number];
  back: Rgb;
}

/** Fonts of Windows, after the one of Prism. */
export const fonts = ["Mona Sans Variable", "Segoe UI", "Bahnschrift", "Impact", "Consolas", "Georgia", "Segoe Print"];

/** Draws the picture so that it covers the screen, then the text. Gives the size of the text. */
export function compose(pen: Pen, { width, height, round }: ScreenInfo, draft: Draft, image: CanvasImageSource | null, size: [number, number]): [number, number] {
  pen.fillStyle = css(draft.back);
  pen.fillRect(0, 0, width, height);
  if (image) {
    const scale = Math.max(width / size[0], height / size[1]) * draft.zoom;
    const [w, h] = [size[0] * scale, size[1] * scale];
    pen.imageSmoothingQuality = "high";
    pen.drawImage(image, (width - w) / 2 + draft.x, (height - h) / 2 + draft.y, w, h);
  }
  const lines = draft.text.split("\n").filter((line) => line.trim());
  if (!lines.length) return [0, 0];
  let letters = draft.textSize * height;
  const font = () => (pen.font = `700 ${letters}px "${draft.font}", "Segoe UI", sans-serif`);
  font();
  const widest = Math.max(...lines.map((line) => pen.measureText(line).width));
  const part = Math.min(1, (width * (round ? 0.82 : 0.94)) / widest);
  letters *= part;
  font();
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  pen.fillStyle = css(draft.textColor);
  const [x, y] = [draft.textPlace[0] * width, draft.textPlace[1] * height];
  lines.forEach((line, i) => pen.fillText(line, x, y + (i - (lines.length - 1) / 2) * letters * 1.15));
  return [widest * part, lines.length * letters * 1.15];
}

/** The type of a file from its first bytes: its name may be wrong. */
function kind(bytes: Uint8Array): string {
  const start = String.fromCharCode(...bytes.subarray(0, 12));
  if (start.startsWith("GIF8")) return "image/gif";
  if (start.startsWith("\xff\xd8")) return "image/jpeg";
  if (start.startsWith("BM")) return "image/bmp";
  if (start.startsWith("RIFF") && start.endsWith("WEBP")) return "image/webp";
  return start.slice(4, 8) === "ftyp" ? "image/avif" : "image/png";
}

/** Pictures of a file, one at a time: a whole animation would take a lot of memory. */
export class Pictures {
  /** Time each picture stays, in milliseconds. */
  delay = 100;
  private constructor(
    readonly count: number,
    readonly size: [number, number],
    private readonly get: (i: number) => Promise<{ image: VideoFrame; close(): void; time: number }>,
    readonly close: () => void,
  ) {}

  static async open(data: ArrayBuffer): Promise<Pictures> {
    const decoder = new ImageDecoder({ data, type: kind(new Uint8Array(data)) });
    // The number of images is only known once both are done.
    await Promise.all([decoder.tracks.ready, decoder.completed]);
    const count = decoder.tracks.selectedTrack?.frameCount ?? 1;
    const get = async (frameIndex: number) => {
      const { image } = await decoder.decode({ frameIndex });
      return { image, close: () => image.close(), time: (image.duration ?? 100_000) / 1000 };
    };
    const first = await get(0);
    const size: [number, number] = [first.image.displayWidth, first.image.displayHeight];
    first.close();
    const pictures = new Pictures(count, size, get, () => decoder.close());
    pictures.delay = first.time;
    return pictures;
  }

  async use(i: number, draw: (image: CanvasImageSource) => void) {
    const { image, close } = await this.get(i);
    draw(image);
    close();
  }
}

const units: Record<Reading, string> = {
  temperature: "°C",
  clock: "MHz",
  usage: "%",
  fan: "RPM",
  pump: "RPM",
  memoryClock: "MHz",
  memoryUsage: "%",
  power: "W",
  threads: "",
  name: "",
};
export const readingName = (reading: Reading) => t[reading === "power" ? "wattage" : reading];
const accents: Rgb[] = [[255, 122, 26], [61, 155, 255], [61, 220, 132]];

/** The readings the current look can show, among those chosen. */
export const shownReadings = ({ info, state }: ScreenStatus) => (info.looks[state.look] ?? []).filter((r) => state.readings.includes(r));

/** The first looks of the cooler show everything at once. The others go from one reading to the next. */
export const atOnce = ({ info, state }: ScreenStatus) => info.round && state.look < 3;

/** What the screen shows. A picture that did not arrive whole is never shown. */
export function contents({ state, picture, progress }: ScreenStatus): ScreenContent[] {
  const ready = !!picture && (picture.sent || progress !== null);
  const list = (state.content === "cycle" ? state.cycle : [state.content]).filter((c) => ready || c !== "picture");
  return list.length ? list : ["readings"];
}

/** Not the drawings of the maker, which are not ours: the same readings, drawn by Prism. */
export function drawReading(pen: Pen, status: ScreenStatus, reading: Reading | undefined) {
  const { info, state, readings } = status;
  const { width, height, round } = info;
  const [x, y] = [width / 2, height / 2];
  const accent = css(info.tinted ? state.color : accents[state.look % accents.length]);
  pen.fillStyle = "#05070b";
  pen.fillRect(0, 0, width, height);
  pen.strokeStyle = accent;
  pen.fillStyle = accent;
  const value = reading && readings[reading];
  const part = value === undefined ? 0.7 : Math.min(1, value / ({ clock: 2500, fan: 3500, pump: 3500, memoryClock: 12000, power: 350, threads: 32 }[reading as string] ?? 100));
  if (round) {
    pen.lineWidth = 6 + (state.look % 4) * 5;
    pen.beginPath();
    pen.arc(x, y, 138, 0.75 * Math.PI, (0.75 + 1.5 * part) * Math.PI);
    pen.stroke();
  } else if (state.look % 3 === 1) pen.fillRect(0, 0, 14, height);
  else pen.fillRect(18, height - 22, (width - 36) * part, state.look % 3 ? 10 : 4);
  if (!reading) return;
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  const text = reading === "name" ? "CPU" : value === undefined ? "" : String(value);
  pen.font = `600 ${round ? 26 : 22}px "Mona Sans Variable", "Segoe UI", sans-serif`;
  pen.fillText(atOnce(status) && state.readings.includes("name") ? "CPU" : readingName(reading), x, text ? y - 56 : y - 12);
  pen.fillStyle = "#fff";
  if (text) {
    pen.font = `700 76px "Mona Sans Variable", "Segoe UI", sans-serif`;
    pen.fillText(text, x, y + 4);
  }
  pen.font = `600 24px "Mona Sans Variable", "Segoe UI", sans-serif`;
  pen.fillText(units[reading], x, text ? y + 58 : y + 24);
}

/** As the card writes a reading over a picture. */
export function drawOver(pen: Pen, { state, readings }: ScreenStatus, reading: Reading) {
  const [x, y] = state.place;
  pen.textAlign = "left";
  pen.textBaseline = "top";
  pen.fillStyle = css(state.color);
  pen.font = `600 20px "Mona Sans Variable", "Segoe UI", sans-serif`;
  pen.fillText(readingName(reading), x, y);
  pen.font = `700 54px "Mona Sans Variable", "Segoe UI", sans-serif`;
  const value = String(readings[reading] ?? "–");
  pen.fillText(value, x, y + 28);
  const after = x + 8 + pen.measureText(value).width;
  pen.font = `600 20px "Mona Sans Variable", "Segoe UI", sans-serif`;
  pen.fillText(units[reading], after, y + 56);
}

/** Stands for the character of the maker. */
export function drawMascot(pen: Pen, { width, height }: ScreenInfo) {
  pen.fillStyle = "#05070b";
  pen.fillRect(0, 0, width, height);
  pen.fillStyle = "#ff7a1a";
  pen.beginPath();
  pen.roundRect(width / 2 - 62, height / 2 - 52, 124, 104, 40);
  pen.fill();
  pen.fillStyle = "#05070b";
  for (const side of [-26, 26]) {
    pen.beginPath();
    pen.ellipse(width / 2 + side, height / 2 - 4, 9, 15, 0, 0, Math.PI * 2);
    pen.fill();
  }
}
