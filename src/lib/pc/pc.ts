// Draws the 3D PC. The model and its baked light come from models/pc.py.
import type { Rgb } from "../types";
import model from "./pc.bin?inline";
import info from "./pc.json";
import lightsUrl from "./lights.webp?inline";
import roomUrl from "./room.webp?inline";

/** Rows of lights, in the order of models/pc.py. The fans go from top to bottom. */
export const ROWS = 7;
/** Rows whose last light touches the first one. */
const RINGS = [1, 4, 5, 6];
const MEMORY = 2;
/** Colours kept for each row. */
const COLUMNS = 64;

/** Where the camera is: turns are in radians, and 0 faces the side window. */
export interface View {
  turn: number;
  tilt: number;
  zoom: number;
}

/** How the drawing is placed on the canvas, in pixels. */
export interface Placement {
  scale: number;
  x: number;
  y: number;
}

/** The middle of the PC, in millimetres and in the units of the drawing. */
const MIDDLE = [0, 0, 222];
export const CENTER = { x: 355, y: 304 };
const SIZE = 1.02;
const DISTANCE = 1900;
/** Pixels of glow for one unit of the drawing. */
const GLOW = 0.32;

type Vector = [number, number, number];

/** Directions of the camera: right, up, and towards it. */
function axes({ turn, tilt }: View): [Vector, Vector, Vector] {
  const [s, c, u, v] = [Math.sin(turn), Math.cos(turn), Math.sin(tilt), Math.cos(tilt)];
  return [
    [c, s, 0],
    [-s * u, c * u, v],
    [s * v, -c * v, u],
  ];
}

const along = (a: Vector, p: number[]) => a[0] * (p[0] - MIDDLE[0]) + a[1] * (p[1] - MIDDLE[1]) + a[2] * (p[2] - MIDDLE[2]);

export type Part = keyof typeof info.boxes;

/** The outline of a part in the units of the drawing, and how far it is. */
export function outline(part: Part, view: View): { d: string; far: number } {
  const [right, up, back] = axes(view);
  const [low, high] = info.boxes[part];
  let far = 0;
  const points = Array.from({ length: 8 }, (_, i) => {
    const p = [0, 1, 2].map((a) => ((i >> a) & 1 ? high : low)[a]);
    const depth = DISTANCE - along(back, p);
    const size = (SIZE * view.zoom * DISTANCE) / depth;
    far += depth / 8;
    return [CENTER.x + along(right, p) * size, CENTER.y - along(up, p) * size];
  }).sort((a, b) => a[0] - b[0] || a[1] - b[1]);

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
  return { d: `M${hull.map((p) => p.map((v) => v.toFixed(1)).join(" ")).join("L")}Z`, far };
}

/** The parts can only be touched through the glass, not through metal. */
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
uniform sampler2D room;
uniform sampler2DArray lights;
uniform sampler2D leds;
uniform float roomScale;
uniform float scales[${ROWS}];
uniform vec3 thirds[${ROWS * 3}];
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
vec3 around(vec3 d) {
  vec3 sky = mix(vec3(0.02, 0.024, 0.032), vec3(0.10, 0.12, 0.155), smoothstep(-0.3, 1.0, d.z));
  sky += vec3(1.0, 0.98, 0.95) * lamp(d, normalize(vec3(-0.55, -0.7, 0.45)), normalize(vec3(0.7, -0.55, 0.0)), 0.16, 0.9);
  sky += vec3(0.7, 0.82, 1.0) * 0.8 * lamp(d, normalize(vec3(0.85, -0.35, 0.35)), normalize(vec3(0.35, 0.85, 0.0)), 0.12, 0.9);
  sky += vec3(0.75, 0.85, 1.0) * 0.6 * lamp(d, normalize(vec3(0.1, 0.9, 0.4)), normalize(vec3(1.0, -0.1, 0.0)), 0.5, 0.25);
  return sky;
}

void main() {
  if (mode == 4) {
    result = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  if (mode == 2) {
    int row = int(vUv.y * 8.0);
    bool ring = row == 1 || row > 3;
    float x = vUv.x * ${COLUMNS}.0 - 0.5;
    int a = int(floor(x));
    ivec2 pair = ivec2(a, a + 1);
    pair = ring ? (pair + ${COLUMNS}) % ${COLUMNS} : clamp(pair, 0, ${COLUMNS - 1});
    vec3 color = mix(texelFetch(leds, ivec2(pair.x, row), 0).rgb, texelFetch(leds, ivec2(pair.y, row), 0).rgb, fract(x));
    // A light that is off is still a piece of frosted plastic.
    result = vec4(max(color, vec3(0.16, 0.18, 0.22)), 1.0);
    return;
  }

  vec3 n = normalize(gl_FrontFacing ? vNormal : -vNormal);
  vec3 v = normalize(eye - vPlace);
  float edge = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 5.0);
  vec3 seen = around(reflect(-v, n));
  if (mode == 3) {
    float amount = 0.022 + 0.5 * edge;
    vec3 light = seen * amount * 1.5;
    result = vec4(shown(light), 0.0);
    result.a = max(result.r, max(result.g, result.b)) * 0.5;
    return;
  }

  vec3 glow = vec3(0.0);
  for (int i = 0; i < ${ROWS}; i++) {
    vec3 part = texture(lights, vec3(vUv, float(i))).rgb;
    part *= part * scales[i];
    glow += thirds[i * 3] * part.r + thirds[i * 3 + 1] * part.g + thirds[i * 3 + 2] * part.b;
  }
  // Rainbows add up to white: keep some of their colours.
  glow = max(mix(vec3(dot(glow, vec3(0.3, 0.5, 0.2))), glow, 1.7), 0.0);
  vec3 lit = texture(room, vUv).rgb;
  lit *= lit * roomScale;

  if (mode == 1) {
    vec3 open = texture(room, vec2(0.012, 0.887)).rgb;
    float fade = smoothstep(1.0, 0.45, length(vPlace.xy / vec2(610.0, 550.0)));
    float shade = clamp(1.0 - dot(lit, vec3(1.0)) / (dot(open * open, vec3(1.0)) * roomScale), 0.0, 1.0);
    vec3 light = shown(glow * 2.2) * fade;
    result = vec4(light, max(shade * fade * 0.75, max(light.r, max(light.g, light.b)) * 0.8));
    return;
  }

  vec3 own = vColor.rgb * vColor.rgb;
  float gloss = vColor.a;
  if (gloss > 0.998) {
    result = vec4(vColor.rgb, 1.0);
    return;
  }
  float open = clamp(dot(lit, vec3(0.6)), 0.0, 1.0);
  vec3 light = own * (lit * 0.75 + glow * 9.0);
  light += glow * gloss * 0.12;
  light += seen * gloss * (0.045 + 0.5 * edge) * open;
  result = vec4(shown(light), 1.0);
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

const bytes = (url: string) => Uint8Array.from(atob(url.slice(url.indexOf(",") + 1)), (c) => c.charCodeAt(0));

async function pixels(url: string) {
  const image = new Image();
  image.src = url;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = image.width;
  canvas.height = image.height;
  const c = canvas.getContext("2d", { willReadFrequently: true })!;
  c.drawImage(image, 0, 0);
  return c.getImageData(0, 0, image.width, image.height);
}

let textures: Promise<[ImageData, ImageData]> | undefined;

/** Everything on the graphics card for one canvas. */
export class PcRenderer {
  readonly #gl: WebGL2RenderingContext;
  #draw!: WebGLProgram;
  #blur!: WebGLProgram;
  #uniforms = new Map<string, WebGLUniformLocation | null>();
  #leds!: WebGLTexture;
  #targets: { frame: WebGLFramebuffer; texture: WebGLTexture; depth: WebGLRenderbuffer | null }[] = [];
  #glowSize = [0, 0];
  #colors = new Uint8Array(COLUMNS * ROWS * 4);
  #thirds = new Float32Array(ROWS * 9);
  #ready = false;

  /** Fails when the browser has no WebGL. */
  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, premultipliedAlpha: true });
    if (!gl) throw new Error("WebGL 2 is not available");
    this.#gl = gl;
  }

  /** Sends the model to the graphics card. Also needed after it was reset. */
  async load() {
    const [room, lights] = await (textures ??= Promise.all([pixels(roomUrl), pixels(lightsUrl)]));
    const gl = this.#gl;
    if (gl.isContextLost()) return;
    this.#uniforms.clear();
    this.#targets = [];
    this.#glowSize = [0, 0];
    this.#draw = this.#program(VERTEX, FRAGMENT);
    this.#blur = this.#program(FLAT, BLUR);

    const data = bytes(model);
    const cut = info.vertices * 20;
    gl.bindVertexArray(gl.createVertexArray());
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data.subarray(0, cut), gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, data.subarray(cut), gl.STATIC_DRAW);
    gl.vertexAttribPointer(0, 3, gl.SHORT, false, 20, 0);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, 20, 8);
    gl.vertexAttribPointer(2, 2, gl.UNSIGNED_SHORT, true, 20, 12);
    gl.vertexAttribPointer(3, 4, gl.UNSIGNED_BYTE, true, 20, 16);
    for (let i = 0; i < 4; i++) gl.enableVertexAttribArray(i);

    // The first row of a picture is its top, but the model counts from the bottom.
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    const flipped = ({ data, width, height }: ImageData) => {
      const rows = new Uint8Array(data.length);
      for (let y = 0; y < height; y++) rows.set(data.subarray(y * width * 4, (y + 1) * width * 4), (height - 1 - y) * width * 4);
      return rows;
    };
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, room.width, room.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, flipped(room));
    this.#smooth(gl.TEXTURE_2D);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, gl.createTexture());
    gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.RGBA8, lights.width, lights.width, ROWS, 0, gl.RGBA, gl.UNSIGNED_BYTE, flipped(lights));
    this.#smooth(gl.TEXTURE_2D_ARRAY);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, (this.#leds = gl.createTexture()));
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, COLUMNS, ROWS, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.#colors);
    this.#smooth(gl.TEXTURE_2D);

    gl.useProgram(this.#draw);
    gl.uniform1i(this.#at(this.#draw, "room"), 0);
    gl.uniform1i(this.#at(this.#draw, "lights"), 1);
    gl.uniform1i(this.#at(this.#draw, "leds"), 2);
    gl.uniform1f(this.#at(this.#draw, "roomScale"), info.room);
    gl.uniform1fv(this.#at(this.#draw, "scales"), info.lights);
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
        const part = r === MEMORY ? Math.round(at - before) : at - before;
        const led = (k: number) => row[RINGS.includes(r) ? (k + n) % n : Math.min(n - 1, Math.max(0, k))];
        const [a, b] = [led(before), led(before + 1)];
        for (let c = 0; c < 3; c++) next[(r * COLUMNS + i) * 4 + c] = Math.round(a[c] + (b[c] - a[c]) * part);
      }
    });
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

  render(view: View, { scale, x, y }: Placement) {
    const gl = this.#gl;
    const { width, height } = this.canvas;
    if (!this.#ready || gl.isContextLost() || !width || !height) return;
    const [right, up, back] = axes(view);
    const size = SIZE * view.zoom * DISTANCE * scale;
    const [cx, cy] = [((x + CENTER.x * scale) / width) * 2 - 1, 1 - ((y + CENTER.y * scale) / height) * 2];
    const [near, far] = [DISTANCE - 900, DISTANCE + 900];
    const depth = back.map((v) => -v);
    const row = (a: number[], b: number) => {
      const own = -(a[0] * MIDDLE[0] + a[1] * MIDDLE[1] + a[2] * MIDDLE[2]);
      return [...a, own + b];
    };
    const w = row(depth, DISTANCE);
    const px = row(right, 0).map((v, i) => (v * size * 2) / width + w[i] * cx);
    const py = row(up, 0).map((v, i) => (v * size * 2) / height + w[i] * cy);
    const pz = w.map((v, i) => (v * (far + near) - (i === 3 ? 2 * far * near : 0)) / (far - near));
    const camera = [0, 1, 2, 3].flatMap((i) => [px[i], py[i], pz[i], w[i]]);

    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.#leds);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, COLUMNS, ROWS, gl.RGBA, gl.UNSIGNED_BYTE, this.#colors);
    gl.useProgram(this.#draw);
    gl.uniformMatrix4fv(this.#at(this.#draw, "camera"), false, camera);
    gl.uniform3fv(this.#at(this.#draw, "eye"), back.map((v, i) => v * DISTANCE + MIDDLE[i]));
    gl.uniform3fv(this.#at(this.#draw, "thirds"), this.#thirds);

    const part = (name: keyof typeof info.ranges, mode: number) => {
      const [start, count] = info.ranges[name];
      gl.uniform1i(this.#at(this.#draw, "mode"), mode);
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, start * 2);
    };

    // The glow first: the lights alone, hidden where the PC hides them.
    const glow = [Math.max(1, Math.round((width / scale) * GLOW)), Math.max(1, Math.round((height / scale) * GLOW))];
    this.#glowTargets(glow[0], glow[1]);
    const [first, second] = this.#targets;
    gl.clearColor(0, 0, 0, 0);
    gl.disable(gl.BLEND);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.bindFramebuffer(gl.FRAMEBUFFER, first.frame);
    gl.viewport(0, 0, glow[0], glow[1]);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    part("body", 4);
    part("lights", 2);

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
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(this.#draw);
    gl.enable(gl.DEPTH_TEST);
    part("ground", 1);
    part("body", 0);
    part("lights", 2);
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.ONE, gl.ONE, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    part("glass", 3);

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
