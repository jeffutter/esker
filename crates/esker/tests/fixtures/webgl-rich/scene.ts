// A WebGL scene: a grid of shaded, rotating cubes drawn with one instanced-style
// loop of draw calls, with every uniform computed from t. Drawing is synchronous
// inside seek; nothing is carried between seeks except the GL objects made in mount.
interface Scene {
  root: ShadowRoot;
  random(): number;
}

let gl: WebGLRenderingContext;
let prog: WebGLProgram;
let count = 0;
let uni: Record<string, WebGLUniformLocation | null> = {};
const seeds: { x: number; y: number; hue: number; spin: number }[] = [];

const VS = `
attribute vec3 pos;
attribute vec3 normal;
uniform mat4 model;
uniform mat4 proj;
varying vec3 vN;
varying vec3 vP;
void main() {
  vec4 w = model * vec4(pos, 1.0);
  vN = mat3(model) * normal;
  vP = w.xyz;
  gl_Position = proj * w;
}`;
const FS = `
precision mediump float;
uniform vec3 color;
uniform float time;
varying vec3 vN;
varying vec3 vP;
void main() {
  vec3 n = normalize(vN);
  vec3 l = normalize(vec3(0.5 + 0.3 * sin(time), 0.8, 0.6));
  float d = max(dot(n, l), 0.0);
  vec3 h = normalize(l + vec3(0.0, 0.0, 1.0));
  float s = pow(max(dot(n, h), 0.0), 24.0);
  gl_FragColor = vec4(color * (0.2 + 0.8 * d) + vec3(s * 0.5), 1.0);
}`;

function shader(type: number, src: string): WebGLShader {
  const sh = gl.createShader(type)!;
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh) ?? "shader");
  return sh;
}

function cube(): { pos: number[]; normal: number[] } {
  const pos: number[] = [];
  const normal: number[] = [];
  const faces: [number[], number[], number[]][] = [
    [[0, 0, 1], [1, 0, 0], [0, 1, 0]],
    [[0, 0, -1], [-1, 0, 0], [0, 1, 0]],
    [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
    [[-1, 0, 0], [0, 0, 1], [0, 1, 0]],
    [[0, 1, 0], [1, 0, 0], [0, 0, -1]],
    [[0, -1, 0], [1, 0, 0], [0, 0, 1]],
  ];
  for (const [n, u, v] of faces) {
    for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]]) {
      for (let i = 0; i < 3; i++) pos.push(n[i] + u[i] * a + v[i] * b);
      normal.push(...n);
    }
  }
  return { pos, normal };
}

function mul(a: number[], b: number[]): number[] {
  const o = new Array(16).fill(0);
  for (let c = 0; c < 4; c++)
    for (let r = 0; r < 4; r++)
      for (let i = 0; i < 4; i++) o[c * 4 + r] += a[i * 4 + r] * b[c * 4 + i];
  return o;
}

function hsv(h: number): [number, number, number] {
  const f = (n: number) => 0.55 + 0.45 * Math.cos(2 * Math.PI * (h + n / 3));
  return [f(0), f(2), f(1)];
}

export default {
  mount(root: ShadowRoot, scene: Scene): void {
    root.innerHTML = `<canvas id="c" style="position:absolute;left:0;top:0"
      width="${innerWidth}" height="${innerHeight}"></canvas>`;
    const canvas = root.getElementById("c") as HTMLCanvasElement;
    const got = canvas.getContext("webgl", { preserveDrawingBuffer: true, antialias: true });
    if (!got) throw new Error("WebGL context could not be created");
    gl = got as WebGLRenderingContext;
    prog = gl.createProgram()!;
    gl.attachShader(prog, shader(gl.VERTEX_SHADER, VS));
    gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog) ?? "link");
    gl.useProgram(prog);
    const { pos, normal } = cube();
    count = pos.length / 3;
    for (const [name, data] of [["pos", pos], ["normal", normal]] as const) {
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
      const loc = gl.getAttribLocation(prog, name);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 3, gl.FLOAT, false, 0, 0);
    }
    for (const n of ["model", "proj", "color", "time"]) uni[n] = gl.getUniformLocation(prog, n);
    for (let i = 0; i < 12; i++)
      seeds.push({ x: 0, y: 0, hue: scene.random(), spin: 0.5 + scene.random() });
    gl.enable(gl.DEPTH_TEST);
  },
  seek(t: number): void {
    const s = t / 1000;
    const w = gl.drawingBufferWidth;
    const h = gl.drawingBufferHeight;
    gl.viewport(0, 0, w, h);
    gl.clearColor(0.04, 0.06, 0.13, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    const f = 1 / Math.tan(0.5);
    const n = 0.1;
    const far = 50;
    const proj = [
      f / (w / h), 0, 0, 0,
      0, f, 0, 0,
      0, 0, (far + n) / (n - far), -1,
      0, 0, (2 * far * n) / (n - far), 0,
    ];
    gl.uniformMatrix4fv(uni.proj, false, proj);
    gl.uniform1f(uni.time, s);
    seeds.forEach((sd, i) => {
      const col = i % 4;
      const row = Math.floor(i / 4);
      const ang = s * sd.spin * 1.5 + i;
      const c = Math.cos(ang);
      const sn = Math.sin(ang);
      const c2 = Math.cos(ang * 0.7);
      const s2 = Math.sin(ang * 0.7);
      const sc = 0.45 + 0.1 * Math.sin(s * 2 + i);
      // rotation about Y then X, scaled, then translated into the grid.
      const ry = [c, 0, -sn, 0, 0, 1, 0, 0, sn, 0, c, 0, 0, 0, 0, 1];
      const rx = [1, 0, 0, 0, 0, c2, s2, 0, 0, -s2, c2, 0, 0, 0, 0, 1];
      const sm = [sc, 0, 0, 0, 0, sc, 0, 0, 0, 0, sc, 0, -3.3 + col * 2.2, -2.2 + row * 2.2, -9, 1];
      gl.uniformMatrix4fv(uni.model, false, mul(sm, mul(ry, rx)));
      const [r, g, b] = hsv(sd.hue + s * 0.1);
      gl.uniform3f(uni.color, r, g, b);
      gl.drawArrays(gl.TRIANGLES, 0, count);
    });
    gl.finish();
  },
};
