// Draws the wall behind everything: white light enters the PC on the left and
// leaves it split into its real colours. Slabs of glass bend it.
import type { Slab } from "./glass";
import type { Rgb } from "./types";

export const RAYS = 20;
/** The most slabs shown at once. */
const SLABS = 6;
/** The wall is a blur: it is drawn small, then stretched. */
const WIDTH = 295;
const HEIGHT = 190;

const VERTEX = `#version 300 es
void main() {
  gl_Position = vec4(vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0, 0.0, 1.0);
}`;

const WALL = `#version 300 es
precision highp float;
uniform bool on;
// The last number is 0 for a ray without a colour.
uniform vec4 rays[${RAYS}];
out vec4 result;

/** 0 before an edge and 1 after it, as if blurred by 2 pixels. */
float after(float d) {
  return 1.0 / (1.0 + exp(-0.851 * d));
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, ${HEIGHT}.0 - gl_FragCoord.y);
  vec3 color = mix(vec3(51.0, 60.0, 76.0), vec3(27.0, 32.0, 41.0), min(1.0, distance(p, vec2(124.0, 86.0)) / 220.0)) / 255.0;
  if (on) {
    float t = (p.x + 5.0) / 115.0;
    float inside = after(p.y - mix(118.0, 91.5, t)) * after(mix(125.0, 96.0, t) - p.y) * after(110.0 - p.x);
    color = mix(color, vec3(1.0), mix(0.04, 0.5, clamp(p.x / 110.0, 0.0, 1.0)) * inside);
  }
  if (p.x > 100.0) {
    float t = (p.x - 110.0) / 200.0;
    float top = mix(90.5, -15.0, t);
    float size = mix(7.0, 225.0, t) / ${RAYS}.0;
    float start = after(p.x - 110.0);
    for (int i = 0; i < ${RAYS}; i++) {
      float y = p.y - top - float(i) * size;
      color = mix(color, rays[i].rgb, 0.62 * rays[i].a * start * max(0.0, after(y) - after(y - size)));
    }
  }
  result = vec4(color, 1.0);
}`;

const GLASS = `#version 300 es
precision highp float;
uniform sampler2D wall;
uniform vec2 size;
uniform int count;
// Centre and half size of each slab
uniform vec4 places[${SLABS}];
// Radius of the left and right corners, then the bezel and the strength
uniform vec4 shapes[${SLABS}];
uniform float blurs[${SLABS}];
out vec4 result;

/** The wall covers the window, whatever its shape. */
vec3 seen(vec2 p) {
  vec2 whole = vec2(${WIDTH}.0, ${HEIGHT}.0);
  vec2 uv = ((p - size / 2.0) / max(size.x / whole.x, size.y / whole.y)) / whole + 0.5;
  return texture(wall, vec2(uv.x, 1.0 - uv.y)).rgb;
}

vec3 frosted(vec2 p, float blur, vec2 low, vec2 high) {
  vec3 sum = vec3(0.0);
  for (int y = -1; y <= 1; y++)
    for (int x = -1; x <= 1; x++)
      sum += seen(clamp(p + vec2(x, y) * blur * 1.22, low, high)) * float((2 - abs(x)) * (2 - abs(y)));
  return sum / 16.0;
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y);
  vec3 color = seen(p);
  for (int i = 0; i < count; i++) {
    vec2 half_ = places[i].zw;
    vec2 d = p - places[i].xy;
    if (any(greaterThan(abs(d), half_ + 1.0))) continue;
    // Only what is inside the round corners is glass.
    float corner = d.x < 0.0 ? shapes[i].x : shapes[i].y;
    vec2 r = abs(d) - half_ + corner;
    float inside = clamp(0.5 - (length(max(r, 0.0)) + min(max(r.x, r.y), 0.0) - corner), 0.0, 1.0);

    // The bend follows the direction to the nearest edge.
    vec2 q = abs(d) - half_ + shapes[i].x;
    float outside = length(max(q, 0.0));
    float depth = shapes[i].x - outside - min(max(q.x, q.y), 0.0);
    vec2 n = outside > 0.0 ? max(q, 0.0) / outside : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    float edge = clamp(1.0 - max(depth, 0.0) / shapes[i].z, 0.0, 1.0);
    vec2 bend = -n * sign(d) * (1.0 - sqrt(1.0 - edge * edge)) * shapes[i].w * 0.5;

    vec2 low = places[i].xy - half_, high = places[i].xy + half_;
    vec3 c = frosted(p + bend, blurs[i], low, high);
    if (edge > 0.0) {
      c.g = frosted(p + bend * 1.25, blurs[i], low, high).g;
      c.b = frosted(p + bend * 1.5, blurs[i], low, high).b;
    }
    c = clamp(mix(vec3(dot(c, vec3(0.213, 0.715, 0.072))), c, 1.35), 0.0, 1.0);
    color = mix(color, c, inside);
  }
  result = vec4(color, 1.0);
}`;

export class RoomRenderer {
  readonly #gl: WebGL2RenderingContext;
  #wall!: WebGLProgram;
  #glass!: WebGLProgram;
  #frame!: WebGLFramebuffer;

  /** Fails when the browser has no fast WebGL. */
  constructor(readonly canvas: HTMLCanvasElement) {
    // Without a graphics card the processor would do all the work, and freeze the window.
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
    if (!gl) throw new Error("WebGL 2 is not available");
    this.#gl = gl;
    this.load();
  }

  /** Also needed after the graphics card was reset. */
  load() {
    const gl = this.#gl;
    this.#wall = this.#program(WALL);
    this.#glass = this.#program(GLASS);
    gl.bindVertexArray(gl.createVertexArray());
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, WIDTH, HEIGHT);
    for (const [name, value] of [
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ]) gl.texParameteri(gl.TEXTURE_2D, name, value);
    this.#frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.#frame);
    // The wall is read from the only texture, so it stays bound while nothing draws into it.
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, gl.getParameter(gl.TEXTURE_BINDING_2D), 0);
  }

  #program(fragment: string) {
    const gl = this.#gl;
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
      throw new Error(gl.getAttachedShaders(program)?.map((s) => gl.getShaderInfoLog(s)).join() ?? "program");
    }
    return program;
  }

  render(on: boolean, rays: (Rgb | undefined)[], slabs: Iterable<Slab>) {
    const gl = this.#gl;
    if (gl.isContextLost()) return;
    // One pixel of the page is enough: nothing here is sharp.
    const { innerWidth: width, innerHeight: height } = window;
    if (this.canvas.width !== width) this.canvas.width = width;
    if (this.canvas.height !== height) this.canvas.height = height;

    const at = (program: WebGLProgram, name: string) => gl.getUniformLocation(program, name);
    gl.useProgram(this.#wall);
    gl.uniform1i(at(this.#wall, "on"), Number(on));
    gl.uniform4fv(at(this.#wall, "rays"), rays.flatMap((c) => (c ? [c[0] / 255, c[1] / 255, c[2] / 255, 1] : [0, 0, 0, 0])));
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.#frame);
    gl.viewport(0, 0, WIDTH, HEIGHT);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    const list = [...slabs].slice(0, SLABS).map(({ element, bezel, strength, blur }) => {
      const { left, top, width, height } = element.getBoundingClientRect();
      const { borderTopLeftRadius, borderTopRightRadius } = getComputedStyle(element);
      const radius = (text: string) => Math.min(parseFloat(text) || 0, width / 2, height / 2);
      return {
        place: [left + width / 2, top + height / 2, width / 2, height / 2],
        shape: [radius(borderTopLeftRadius), radius(borderTopRightRadius), bezel, strength],
        blur,
      };
    });
    gl.useProgram(this.#glass);
    gl.uniform2f(at(this.#glass, "size"), width, height);
    gl.uniform1i(at(this.#glass, "count"), list.length);
    if (list.length) {
      gl.uniform4fv(at(this.#glass, "places"), list.flatMap((s) => s.place));
      gl.uniform4fv(at(this.#glass, "shapes"), list.flatMap((s) => s.shape));
      gl.uniform1fv(at(this.#glass, "blurs"), list.map((s) => s.blur));
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, width, height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
