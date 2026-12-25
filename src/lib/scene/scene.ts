// Draws the 3D objects: the PC, the monitor, the keyboard and the mouse with its
// mat. The models and their baked light come from models/scene.py.
import type { Rgb } from "../types";
import lightsUrl from "./lights.webp?inline";
import roomUrl from "./room.webp?inline";
import model from "./scene.bin?inline";
import info from "./scene.json";

/** Rows of lights, in the order of ROWS in models/scene.py. */
export const ROWS = 10;
const MEMORY = 2;
const KEYBOARD = 7;
/** Rows whose last light touches the first one. */
const RINGS = [1, 4, 5, 6, 9];
/** Colours kept for each row: one for each key of the largest keyboard. */
const COLUMNS = 132;

export type ModelId = keyof typeof info.models;

/** How an object is seen: turns are in radians, and 0 is its front. */
export interface View {
  turn: number;
  tilt: number;
  /** 1 leaves it in its place, more brings it to the middle and closer. */
  zoom: number;
}

/** Left, top, width and height, in the units of the drawing. */
export type Area = [number, number, number, number];

/** Where the middle of an object is drawn, and the size of a millimetre. */
export interface Placement {
  x: number;
  y: number;
  size: number;
}

type Vector = [number, number, number];
type Box = number[][];

/** How far the camera is, in millimetres, and the first view of each object. */
const CAMERAS: Record<ModelId, { distance: number; home: View; lowest: number }> = {
  pc: { distance: 1900, home: { turn: 0.5, tilt: 0.17, zoom: 1 }, lowest: -0.3 },
  monitor: { distance: 1900, home: { turn: -0.38, tilt: 0.12, zoom: 1 }, lowest: -0.1 },
  keyboard: { distance: 1300, home: { turn: 0.14, tilt: 0.8, zoom: 1 }, lowest: 0.05 },
  keyboardFull: { distance: 1300, home: { turn: 0.14, tilt: 0.8, zoom: 1 }, lowest: 0.05 },
  mousepad: { distance: 1200, home: { turn: 0.14, tilt: 0.8, zoom: 1 }, lowest: 0.05 },
};
export const home = (id: ModelId) => CAMERAS[id].home;
export const lowest = (id: ModelId) => CAMERAS[id].lowest;

/** The small screens inside the PC: their middle, and half of their size, in millimetres. */
const SCREENS = {
  cooler: { at: [-95, -9.1, 290], half: [30.4, 30.4], round: true },
  gpu: { at: [4, -97.8, 174], half: [21.6, 11.5], round: false },
};
export type ScreenId = keyof typeof SCREENS;
const SCREEN_IDS = Object.keys(SCREENS) as ScreenId[];
/** Points around each of them. */
const AROUND = 48;

/** Pixels of glow for one unit of the drawing. */
const GLOW = 0.32;

/** Directions of the camera: right, up, and towards it. */
function axes({ turn, tilt }: View): [Vector, Vector, Vector] {
  const [s, c, u, v] = [Math.sin(turn), Math.cos(turn), Math.sin(tilt), Math.cos(tilt)];
  return [
    [c, s, 0],
    [-s * u, c * u, v],
    [s * v, -c * v, u],
  ];
}

const boxes = (id: ModelId) => info.models[id].boxes as unknown as Record<string, Box>;

/** The corners of a box as seen by the camera, in millimetres around the middle. */
function corners(id: ModelId, [low, high]: Box, view: View) {
  const [right, up, back] = axes(view);
  const { middle } = info.models[id];
  const { distance } = CAMERAS[id];
  const along = (a: Vector, p: number[]) => a.reduce((sum, v, i) => sum + v * (p[i] - middle[i]), 0);
  return Array.from({ length: 8 }, (_, i) => {
    const p = [0, 1, 2].map((a) => ((i >> a) & 1 ? high : low)[a]);
    const depth = distance - along(back, p);
    return { x: (along(right, p) * distance) / depth, y: (-along(up, p) * distance) / depth, depth };
  });
}

/** The parts of an object that decide how much room it takes. */
const WHOLE: Record<ModelId, string[]> = {
  pc: ["pc"],
  monitor: ["monitor", "stand"],
  keyboard: ["keyboard"],
  keyboardFull: ["keyboardFull"],
  mousepad: ["mousepad"],
};

function bounds(id: ModelId, view: View) {
  const points = WHOLE[id].flatMap((part) => corners(id, boxes(id)[part], view));
  const [xs, ys] = [points.map((p) => p.x), points.map((p) => p.y)];
  return { left: Math.min(...xs), right: Math.max(...xs), top: Math.min(...ys), bottom: Math.max(...ys) };
}

/** Places an object so that no turn makes it leave its area. */
export function place(id: ModelId, view: View, area: Area): Placement {
  const largest = (v: View) => {
    const { left, right, top, bottom } = bounds(id, v);
    return Math.min(area[2] / (right - left), area[3] / (bottom - top));
  };
  const size = Math.min(largest(view), largest(home(id)));
  const { left, right, top, bottom } = bounds(id, view);
  return {
    size,
    x: area[0] + area[2] / 2 - ((left + right) / 2) * size,
    y: area[1] + area[3] / 2 - ((top + bottom) / 2) * size,
  };
}

/** The outline of a part in the units of the drawing, and how far it is. */
export function outline(id: ModelId, part: string, view: View, at: Placement): { d: string; far: number } {
  const seen = corners(id, boxes(id)[part], view);
  const points = seen.map((p) => [at.x + p.x * at.size, at.y + p.y * at.size]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  // Convex hull, one side after the other
  const half = (list: number[][]) => {
    const hull: number[][] = [];
    for (const p of list) {
      for (;;) {
        const [a, b] = hull.slice(-2);
        if (!b || (b[0] - a[0]) * (p[1] - a[1]) > (b[1] - a[1]) * (p[0] - a[0])) break;
        hull.pop();
      }
      hull.push(p);
    }
    return hull.slice(0, -1);
  };
  const hull = [...half(points), ...half(points.reverse())];
  return {
    d: `M${hull.map((p) => p.map((v) => v.toFixed(1)).join(" ")).join("L")}Z`,
    far: seen.reduce((sum, p) => sum + p.depth, 0),
  };
}

/** The parts inside the PC can only be touched through the glass, not through metal. */
export const inSight = ({ turn, tilt }: View) => tilt < 1.2 && Math.cos(turn - 0.45) > -0.35;

const VERTEX = `#version 300 es
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec4 color;
uniform mat4 camera;
out vec3 vPlace;
out vec3 vNormal;
out vec2 vUv;
out vec4 vColor;
void main() {
  vPlace = place / 40.0;
  vNormal = normal;
  vUv = uv;
  vColor = color;
  gl_Position = camera * vec4(vPlace, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
precision highp sampler2DArray;
in vec3 vPlace;
in vec3 vNormal;
in vec2 vUv;
in vec4 vColor;
uniform int mode;
uniform vec3 eye;
uniform sampler2DArray room;
uniform sampler2DArray lights;
uniform sampler2D leds;
uniform sampler2D face;
uniform float roomScale;
// Where the object is in the pictures: corner, size and layer, then its lights
uniform vec4 roomAt;
uniform int first;
uniform int count;
uniform float scales[7];
uniform vec3 thirds[21];
// Half the width of the keyboard, or 0
uniform float keys;
// Centre and half size of the ground
uniform vec4 around;
uniform float fade;
// How strongly the lights show on the ground
uniform float spill;
out vec4 result;

vec3 shown(vec3 light) {
  return pow(1.0 - exp(-light), vec3(1.0 / 2.2));
}

// The room that the glass and the metal reflect: a few long lamps in the dark.
float lamp(vec3 d, vec3 to, vec3 across, float wide, float tall) {
  float facing = dot(d, to);
  vec3 p = d / max(facing, 0.001);
  float x = dot(p, across);
  float y = dot(p, cross(to, across));
  return step(0.0, facing) * smoothstep(wide, wide * 0.55, abs(x)) * smoothstep(tall, tall * 0.6, abs(y));
}
vec3 reflected(vec3 d) {
  vec3 sky = mix(vec3(0.02, 0.024, 0.032), vec3(0.10, 0.12, 0.155), smoothstep(-0.3, 1.0, d.z));
  sky += vec3(1.0, 0.98, 0.95) * lamp(d, normalize(vec3(-0.55, -0.7, 0.45)), normalize(vec3(0.7, -0.55, 0.0)), 0.16, 0.9);
  sky += vec3(0.7, 0.82, 1.0) * 0.8 * lamp(d, normalize(vec3(0.85, -0.35, 0.35)), normalize(vec3(0.35, 0.85, 0.0)), 0.12, 0.9);
  sky += vec3(0.75, 0.85, 1.0) * 0.6 * lamp(d, normalize(vec3(0.1, 0.9, 0.4)), normalize(vec3(1.0, -0.1, 0.0)), 0.5, 0.25);
  return sky;
}

vec3 led(int row, float at) {
  return texelFetch(leds, ivec2(int(clamp(at, 0.0, 0.9999) * ${COLUMNS}.0), row), 0).rgb;
}

float line(vec2 p, vec2 a, vec2 b) {
  vec2 d = b - a;
  return length(p - a - d * clamp(dot(p - a, d) / dot(d, d), 0.0, 1.0));
}

// The picture on the monitor: a prism splits white light into the colours of its lights.
vec3 picture(vec2 uv) {
  vec2 p = vec2(uv.x * 260.0, (1.0 - uv.y) * 146.0);
  float soft = max(fwidth(p.x), 0.3);
  vec3 color = mix(vec3(0.075, 0.095, 0.135), vec3(0.05, 0.062, 0.09), uv.x);
  color = mix(color, vec3(0.9), 0.9 * (1.0 - smoothstep(1.2, 1.2 + soft, line(p, vec2(-4.0, 99.0), vec2(104.0, 74.0)))));
  float t = (p.x - 134.0) / 128.0;
  float at = (p.y - mix(66.0, 48.0, t)) / mix(14.4, 96.0, t);
  if (t > 0.0 && at > 0.0 && at < 1.0) {
    float i = floor(at * 8.0);
    color = mix(color, led(9, (i + 0.5) / 8.0), 0.95 - mod(i, 2.0) * 0.22);
  }
  vec2 a = vec2(121.0, 36.0), b = vec2(157.0, 100.0), c = vec2(85.0, 100.0);
  if (p.y < 100.0 && abs(p.x - 121.0) < (p.y - 36.0) * 0.5625) color = vec3(0.114, 0.145, 0.196);
  float edge = min(line(p, a, b), min(line(p, b, c), line(p, c, a)));
  return mix(color, vec3(0.92), 1.0 - smoothstep(1.2, 1.2 + soft, edge));
}

vec4 shade() {
  if (mode == 4) return vec4(0.0, 0.0, 0.0, 1.0);
  if (mode == 2) {
    int row = int(vUv.y * 16.0);
    if (row == ${KEYBOARD}) return vec4(max(led(row, vUv.x), vec3(0.16, 0.18, 0.22)), 1.0);
    bool ring = row == 1 || (row > 3 && row < 7) || row == 9;
    float x = vUv.x * ${COLUMNS}.0 - 0.5;
    int a = int(floor(x));
    ivec2 pair = ivec2(a, a + 1);
    pair = ring ? (pair + ${COLUMNS}) % ${COLUMNS} : clamp(pair, 0, ${COLUMNS - 1});
    vec3 color = mix(texelFetch(leds, ivec2(pair.x, row), 0).rgb, texelFetch(leds, ivec2(pair.y, row), 0).rgb, fract(x));
    // A light that is off is still a piece of frosted plastic.
    return vec4(max(color, vec3(0.16, 0.18, 0.22)), 1.0);
  }

  vec3 n = normalize(gl_FrontFacing ? vNormal : -vNormal);
  vec3 v = normalize(eye - vPlace);
  float edge = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 5.0);
  vec3 seen = reflected(reflect(-v, n));
  if (mode == 3) {
    float amount = 0.022 + 0.5 * edge;
    vec3 light = seen * amount * 1.5;
    vec4 result = vec4(shown(light), 0.0);
    result.a = max(result.r, max(result.g, result.b)) * 0.5;
    return result;
  }

  if (mode == 5) {
    return vec4(picture(vUv) + shown(seen * (0.03 + 0.5 * edge)) * 0.35, 1.0);
  }

  if (mode == 6) {
    return vec4(texture(face, vUv).rgb + shown(seen * (0.03 + 0.5 * edge)) * 0.35, 1.0);
  }

  vec3 glow = vec3(0.0);
  for (int i = 0; i < count; i++) {
    vec3 part = texture(lights, vec3(vUv, float(first + i))).rgb;
    part *= part * scales[i];
    if (keys > 0.0) {
      // The keys are too many to bake: their light takes the colour of its column.
      vec3 near = texture(leds, vec2(vPlace.x / keys * 0.5 + 0.5, (${ROWS}.0 + 0.5) / ${ROWS + 1}.0)).rgb;
      glow += pow(near, vec3(2.2)) * part.r;
    } else glow += thirds[i * 3] * part.r + thirds[i * 3 + 1] * part.g + thirds[i * 3 + 2] * part.b;
  }
  // Rainbows add up to white: keep some of their colours.
  glow = max(mix(vec3(dot(glow, vec3(0.3, 0.5, 0.2))), glow, 1.7), 0.0);
  vec3 lit = texture(room, vec3(roomAt.xy + vUv * roomAt.z, roomAt.w)).rgb;
  lit *= lit * roomScale;

  if (mode == 1) {
    vec3 open = texture(room, vec3(roomAt.xy + vec2(0.012, 0.887) * roomAt.z, roomAt.w)).rgb;
    float near = smoothstep(1.0, 0.45, length((vPlace.xy - around.xy) / around.zw));
    float shadow = clamp(1.0 - dot(lit, vec3(1.0)) / (dot(open * open, vec3(1.0)) * roomScale), 0.0, 1.0);
    vec3 light = shown(glow * spill) * near;
    return vec4(light, max(shadow * near * 0.75, max(light.r, max(light.g, light.b)) * 0.8));
  }

  vec3 own = vColor.rgb * vColor.rgb;
  float gloss = vColor.a;
  if (gloss > 0.998) {
    return vec4(vColor.rgb, 1.0);
  }
  float open = clamp(dot(lit, vec3(0.6)), 0.0, 1.0);
  vec3 light = own * (lit * 0.75 + glow * 9.0);
  light += glow * gloss * 0.12;
  light += seen * gloss * (0.045 + 0.5 * edge) * open;
  return vec4(shown(light), 1.0);
}

void main() {
  result = shade() * fade;
}`;

const FLAT = `#version 300 es
out vec2 at;
void main() {
  at = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(at * 2.0 - 1.0, 0.0, 1.0);
}`;

const BLUR = `#version 300 es
precision highp float;
in vec2 at;
uniform sampler2D picture;
uniform vec2 move;
uniform bool last;
out vec4 result;
void main() {
  if (last) {
    vec3 c = texture(picture, at).rgb * 1.25;
    result = vec4(c, max(c.r, max(c.g, c.b)));
    return;
  }
  vec3 sum = vec3(0.0);
  float total = 0.0;
  for (int i = -8; i <= 8; i++) {
    float w = exp(-float(i * i) / 26.0);
    sum += texture(picture, at + move * float(i)).rgb * w;
    total += w;
  }
  result = vec4(sum / total, 1.0);
}`;

/** The file is compressed, because the card for Home Assistant carries it as text. */
const unpack = (packed: Uint8Array<ArrayBuffer>) =>
  new Response(new Blob([packed]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();

const bytes = (url: string) => Uint8Array.from(atob(url.slice(url.indexOf(",") + 1)), (c) => c.charCodeAt(0));

/** The first row of a picture is its top, but the model counts from the bottom. */
async function picture(url: string) {
  const image = new Image();
  image.src = url;
  await image.decode();
  return createImageBitmap(image, { imageOrientation: "flipY", premultiplyAlpha: "none" });
}

/** One object to draw. */
export interface Shown {
  id: ModelId;
  view: View;
  /** In pixels of the canvas. */
  at: Placement;
  /** From 0 to 1, for an object that leaves room to another. */
  fade: number;
}

/** Everything on the graphics card for one canvas. */
export class SceneRenderer {
  readonly #gl: WebGL2RenderingContext;
  #draw!: WebGLProgram;
  #blur!: WebGLProgram;
  #uniforms = new Map<string, WebGLUniformLocation | null>();
  #leds!: WebGLTexture;
  #model!: WebGLVertexArrayObject;
  #flat!: WebGLVertexArrayObject;
  #faces = new Map<ScreenId, WebGLTexture>();
  #targets: { frame: WebGLFramebuffer; texture: WebGLTexture; depth: WebGLRenderbuffer | null }[] = [];
  #glowSize = [0, 0];
  #colors = new Uint8Array(COLUMNS * (ROWS + 1) * 4);
  #thirds = new Float32Array(ROWS * 9);
  #ready = false;

  /** Fails when the browser has no fast WebGL. */
  constructor(readonly canvas: HTMLCanvasElement) {
    // Without a graphics card the processor would do all the work, and freeze the window.
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, premultipliedAlpha: true, failIfMajorPerformanceCaveat: true });
    if (!gl) throw new Error("WebGL 2 is not available");
    this.#gl = gl;
  }

  /** Sends the model to the graphics card. Also needed after it was reset. */
  async load() {
    // Read again each time: keeping them would cost more memory than it saves time.
    const [room, lights, data] = await Promise.all([picture(roomUrl), picture(lightsUrl), unpack(bytes(model))]);
    const gl = this.#gl;
    if (gl.isContextLost()) return;
    this.#uniforms.clear();
    this.#targets = [];
    this.#faces.clear();
    this.#glowSize = [0, 0];
    this.#draw = this.#program(VERTEX, FRAGMENT);
    this.#blur = this.#program(FLAT, BLUR);

    const cut = info.vertices * 20;
    gl.bindVertexArray((this.#model = gl.createVertexArray()));
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(data, 0, cut), gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(data, cut), gl.STATIC_DRAW);
    gl.vertexAttribPointer(0, 3, gl.SHORT, false, 20, 0);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, 20, 8);
    gl.vertexAttribPointer(2, 2, gl.UNSIGNED_SHORT, true, 20, 12);
    gl.vertexAttribPointer(3, 4, gl.UNSIGNED_BYTE, true, 20, 16);
    for (let i = 0; i < 4; i++) gl.enableVertexAttribArray(i);

    this.#flat = this.#screens();
    gl.bindVertexArray(this.#model);

    for (const [i, image] of [room, lights].entries()) {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, gl.createTexture());
      const { width } = image;
      gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.RGBA8, width, width, image.height / width, 0, gl.RGBA, gl.UNSIGNED_BYTE, image);
      image.close();
      this.#smooth(gl.TEXTURE_2D_ARRAY);
    }
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, (this.#leds = gl.createTexture()));
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, COLUMNS, ROWS + 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.#colors);
    this.#smooth(gl.TEXTURE_2D);

    gl.useProgram(this.#draw);
    gl.uniform1i(this.#at(this.#draw, "room"), 0);
    gl.uniform1i(this.#at(this.#draw, "lights"), 1);
    gl.uniform1i(this.#at(this.#draw, "leds"), 2);
    gl.uniform1i(this.#at(this.#draw, "face"), 4);
    gl.useProgram(this.#blur);
    gl.uniform1i(this.#at(this.#blur, "picture"), 3);
    this.#ready = true;
  }

  #program(vertex: string, fragment: string) {
    const gl = this.#gl;
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "program");
    return program;
  }

  #at(program: WebGLProgram, name: string) {
    if (!this.#uniforms.has(name)) this.#uniforms.set(name, this.#gl.getUniformLocation(program, name));
    return this.#uniforms.get(name)!;
  }

  #smooth(kind: number) {
    const gl = this.#gl;
    gl.texParameteri(kind, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(kind, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(kind, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  /** Two small pictures where the glow is drawn and blurred. */
  #glowTargets(width: number, height: number) {
    if (this.#glowSize[0] === width && this.#glowSize[1] === height) return;
    const gl = this.#gl;
    for (const { frame, texture, depth } of this.#targets) {
      gl.deleteFramebuffer(frame);
      gl.deleteTexture(texture);
      gl.deleteRenderbuffer(depth);
    }
    gl.activeTexture(gl.TEXTURE3);
    this.#targets = [true, false].map((first) => {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      this.#smooth(gl.TEXTURE_2D);
      const frame = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
      const depth = first ? gl.createRenderbuffer() : null;
      if (depth) {
        gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
        gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, width, height);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
      }
      return { frame, texture, depth };
    });
    this.#glowSize = [width, height];
  }

  /** The shapes of the small screens: a fan of triangles for each. */
  #screens() {
    const gl = this.#gl;
    const points = SCREEN_IDS.flatMap((id) => {
      const { at, half, round } = SCREENS[id];
      return Array.from({ length: AROUND }, (_, i) => {
        const angle = ((i + 0.5) / AROUND) * Math.PI * 2;
        // Four corners, some of them many times, or a circle
        const [x, y] = [Math.cos(angle), Math.sin(angle)].map((v) => (round ? v : Math.sign(v)));
        // Like the model: 40 for a millimetre, then the way it faces and its picture
        return [(at[0] + x * half[0]) * 40, at[1] * 40, (at[2] + y * half[1]) * 40, 0, -1, 0, x / 2 + 0.5, 0.5 - y / 2];
      }).flat();
    });
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(points), gl.STATIC_DRAW);
    for (const [i, size, from] of [[0, 3, 0], [1, 3, 12], [2, 2, 24]]) {
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, 32, from);
      gl.enableVertexAttribArray(i);
    }
    return array;
  }

  /** Changes what a small screen shows. Returns false when it stays dark. */
  show(id: ScreenId, face: HTMLCanvasElement | undefined): boolean {
    const gl = this.#gl;
    if (!this.#ready || gl.isContextLost()) return false;
    let texture = this.#faces.get(id);
    if (!face) {
      gl.deleteTexture(texture ?? null);
      return this.#faces.delete(id);
    }
    if (!texture) this.#faces.set(id, (texture = gl.createTexture()));
    gl.activeTexture(gl.TEXTURE4);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, face);
    this.#smooth(gl.TEXTURE_2D);
    // It is drawn much smaller than it is.
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    return true;
  }

  /** Takes the colours of each row. Returns false when nothing changed. */
  paint(rows: Rgb[][]): boolean {
    const next = new Uint8Array(this.#colors.length);
    rows.forEach((row, r) => {
      const n = row.length;
      if (!n) return;
      for (let i = 0; i < COLUMNS; i++) {
        // Light blends from one LED to the next, except between two memory sticks.
        const at = ((i + 0.5) / COLUMNS) * n - 0.5;
        const before = Math.floor(at);
        const part = r === MEMORY || r === KEYBOARD ? Math.round(at - before) : at - before;
        const led = (k: number) => row[RINGS.includes(r) ? (k + n) % n : Math.min(n - 1, Math.max(0, k))];
        const [a, b] = [led(before), led(before + 1)];
        for (let c = 0; c < 3; c++) next[(r * COLUMNS + i) * 4 + c] = Math.round(a[c] + (b[c] - a[c]) * part);
      }
    });
    // Below the rows: the mean colour of each column of six keys, from left to right.
    const keys = rows[KEYBOARD];
    const columns = Math.max(1, Math.round(keys.length / 6));
    for (let i = 0; keys.length && i < COLUMNS; i++) {
      const start = Math.floor(((i + 0.5) / COLUMNS) * columns) * 6;
      const column = keys.slice(start, start + 6);
      for (let c = 0; c < 3; c++) next[(ROWS * COLUMNS + i) * 4 + c] = column.reduce((sum, k) => sum + k[c], 0) / Math.max(1, column.length);
    }
    if (next.every((v, i) => v === this.#colors[i])) return false;
    this.#colors = next;

    // What the first, middle and last lights of each row send to the surfaces, on average.
    this.#thirds.fill(0);
    for (let r = 0; r < ROWS; r++) {
      for (let k = 0; k < 3; k++) {
        let total = 0;
        for (let i = 0; i < COLUMNS; i++) {
          let far = Math.abs((i + 0.5) / COLUMNS - (k * 2 + 1) / 6);
          far = Math.min(far, 1 - far);
          const weight = Math.max(0, 1 - 3 * far);
          total += weight;
          for (let c = 0; c < 3; c++) this.#thirds[(r * 3 + k) * 3 + c] += weight * (next[(r * COLUMNS + i) * 4 + c] / 255) ** 2.2;
        }
        for (let c = 0; c < 3; c++) this.#thirds[(r * 3 + k) * 3 + c] /= total;
      }
    }
    return true;
  }

  /** Draws the objects in order. `unit` is the size in pixels of a unit of the drawing. */
  render(shown: Shown[], unit: number) {
    const gl = this.#gl;
    const { width, height } = this.canvas;
    if (!this.#ready || gl.isContextLost() || !width || !height) return;
    const set = (name: string) => this.#at(this.#draw, name);

    const aim = ({ id, view, at, fade }: Shown) => {
      const { middle, ground, room, roomAt, layer, scales, rows, boxes } = info.models[id];
      const { distance } = CAMERAS[id];
      const [right, up, back] = axes(view);
      const size = at.size * distance;
      const [cx, cy] = [(at.x / width) * 2 - 1, 1 - (at.y / height) * 2];
      const [near, far] = [distance - 900, distance + 900];
      const row = (a: number[], b: number) => [...a, b - a.reduce((sum, v, i) => sum + v * middle[i], 0)];
      const w = row(back.map((v) => -v), distance);
      const px = row(right, 0).map((v, i) => (v * size * 2) / width + w[i] * cx);
      const py = row(up, 0).map((v, i) => (v * size * 2) / height + w[i] * cy);
      const pz = w.map((v, i) => (v * (far + near) - (i === 3 ? 2 * far * near : 0)) / (far - near));
      gl.uniformMatrix4fv(set("camera"), false, [0, 1, 2, 3].flatMap((i) => [px[i], py[i], pz[i], w[i]]));
      gl.uniform3fv(set("eye"), back.map((v, i) => v * distance + middle[i]));
      gl.uniform4f(set("roomAt"), roomAt[1], roomAt[2], roomAt[3], roomAt[0]);
      gl.uniform1f(set("roomScale"), room);
      gl.uniform1i(set("first"), layer);
      gl.uniform1i(set("count"), scales.length);
      gl.uniform1fv(set("scales"), scales);
      gl.uniform3fv(set("thirds"), rows.flatMap((r) => [...this.#thirds.subarray(r * 9, r * 9 + 9)]));
      gl.uniform1f(set("keys"), id.startsWith("keyboard") ? (boxes as unknown as Record<string, Box>)[id][1][0] - 10 : 0);
      gl.uniform4f(set("around"), ground[0], ground[1], ground[2] - 10, ground[3] - 10);
      gl.uniform1f(set("fade"), fade);
      gl.uniform1f(set("spill"), id === "pc" ? 2.2 : 0.16);
    };
    const part = (id: ModelId, name: "body" | "ground" | "lights" | "glass" | "screen", mode: number) => {
      const [start, count] = info.models[id].ranges[name];
      gl.uniform1i(set("mode"), mode);
      if (count) gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, start * 4);
    };

    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.#leds);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, COLUMNS, ROWS + 1, gl.RGBA, gl.UNSIGNED_BYTE, this.#colors);

    // The glow first: the lights alone, hidden where something hides them.
    const glow = [Math.max(1, Math.round((width / unit) * GLOW)), Math.max(1, Math.round((height / unit) * GLOW))];
    this.#glowTargets(glow[0], glow[1]);
    const [first, second] = this.#targets;
    gl.useProgram(this.#draw);
    gl.clearColor(0, 0, 0, 0);
    gl.disable(gl.BLEND);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.bindFramebuffer(gl.FRAMEBUFFER, first.frame);
    gl.viewport(0, 0, glow[0], glow[1]);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const one of shown) {
      gl.clear(gl.DEPTH_BUFFER_BIT);
      aim(one);
      part(one.id, "body", 4);
      part(one.id, "screen", 4);
      part(one.id, "lights", 2);
    }

    gl.useProgram(this.#blur);
    gl.disable(gl.DEPTH_TEST);
    gl.activeTexture(gl.TEXTURE3);
    gl.uniform1i(this.#at(this.#blur, "last"), 0);
    for (const [from, to, dx, dy] of [[first, second, 1, 0], [second, first, 0, 1]] as const) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, to.frame);
      gl.bindTexture(gl.TEXTURE_2D, from.texture);
      gl.uniform2f(this.#at(this.#blur, "move"), dx / glow[0], dy / glow[1]);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, width, height);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.#draw);
    // The shadows and the light on the ground may reach under another object.
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    for (const one of shown) {
      if (one.view.tilt <= 0) continue;
      aim(one);
      part(one.id, "ground", 1);
    }
    gl.enable(gl.DEPTH_TEST);
    for (const one of shown) {
      gl.disable(gl.BLEND);
      gl.depthMask(true);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      aim(one);
      part(one.id, "body", 0);
      part(one.id, "screen", 5);
      if (one.id === "pc" && this.#faces.size) {
        gl.bindVertexArray(this.#flat);
        gl.activeTexture(gl.TEXTURE4);
        gl.uniform1i(set("mode"), 6);
        for (const [id, texture] of this.#faces) {
          gl.bindTexture(gl.TEXTURE_2D, texture);
          gl.drawArrays(gl.TRIANGLE_FAN, SCREEN_IDS.indexOf(id) * AROUND, AROUND);
        }
        gl.bindVertexArray(this.#model);
        gl.activeTexture(gl.TEXTURE3);
      }
      part(one.id, "lights", 2);
      gl.enable(gl.BLEND);
      gl.blendFuncSeparate(gl.ONE, gl.ONE, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      part(one.id, "glass", 3);
    }

    gl.useProgram(this.#blur);
    gl.disable(gl.DEPTH_TEST);
    gl.bindTexture(gl.TEXTURE_2D, first.texture);
    gl.uniform1i(this.#at(this.#blur, "last"), 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Frees the graphics card at once: browsers allow few drawings at a time. */
  close() {
    this.#ready = false;
    this.#gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
