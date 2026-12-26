// Vidro no estilo Liquid Glass da Apple: desfoca, tinge e refrata a foto do que está atrás da janela.
// Refração e brilho adaptados de https://github.com/archisvaze/liquid-glass (MIT, © 2026 Archis Vaze).

export type Tone = 'light' | 'dark';

export interface Backdrop {
  width: number;
  height: number;
  /** BGRA, de cima para baixo. */
  pixels: Uint8Array;
}

/** Formato montado em `backdrop.rs`. */
export function parseBackdrop(data: ArrayBuffer): Backdrop | null {
  if (data.byteLength < 8) return null;
  const header = new DataView(data);
  return { width: header.getUint32(0, true), height: header.getUint32(4, true), pixels: new Uint8Array(data, 8) };
}

/** Como no iOS, o vidro fica claro sobre fundo claro e escuro sobre fundo escuro. */
export function toneOf({ width, height, pixels }: Backdrop): Tone {
  const STEP = 8;
  let sum = 0;
  let count = 0;
  for (let y = 0; y < height; y += STEP) {
    for (let x = 0; x < width; x += STEP) {
      const at = (y * width + x) * 4;
      sum += 0.114 * pixels[at] + 0.587 * pixels[at + 1] + 0.299 * pixels[at + 2];
      count++;
    }
  }
  return sum / count > 150 ? 'light' : 'dark';
}

const VERTEX = `#version 300 es
void main() {
  gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;

uniform sampler2D backdrop;
uniform vec2 size;     // do vidro, em pixels da tela
uniform float radius;
uniform float scale;   // pixels da tela por pixel da página
uniform float light;   // 1 no vidro claro
out vec4 result;

const float BEZEL = 30.0;
const float THICKNESS = 62.0;
const float IOR = 1.9;

float edge(vec2 p) {
  vec2 q = abs(p) - size * 0.5 + radius;
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - radius;
}

float surface(float t) {
  float s = 1.0 - t;
  return pow(1.0 - s * s * s * s, 0.25);
}

// O vidro fica sempre no centro da janela. Os mipmaps deixam o desfoque liso com poucas leituras.
vec3 blurred(vec2 p, float blur) {
  vec2 pixels = vec2(textureSize(backdrop, 0));
  float level = max(0.0, log2(blur * 0.5));
  vec3 sum = vec3(0.0);
  for (int i = 0; i < 32; i++) {
    float angle = float(i) * 2.39996;
    vec2 offset = vec2(cos(angle), sin(angle)) * sqrt((float(i) + 0.5) / 32.0) * blur;
    sum += textureLod(backdrop, (p + offset) / pixels + 0.5, level).bgr;
  }
  return sum / 32.0;
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y) - size * 0.5;
  float inside = -edge(p);
  if (inside <= 0.0) {
    result = vec4(0.0);
    return;
  }
  float bezel = min(BEZEL * scale, radius - 1.0);
  float t = clamp(inside / bezel, 0.0, 1.0);

  // Lei de Snell na borda curva.
  float height = surface(t);
  float slope = atan((surface(min(t + 0.001, 1.0)) - height) / 0.001 * THICKNESS * scale / bezel);
  float shift = height * THICKNESS * scale * (tan(slope) - tan(asin(sin(slope) / IOR)));
  shift = min(shift, 70.0 * scale);
  vec2 outward = normalize(vec2(edge(p + vec2(0.5, 0.0)), edge(p + vec2(0.0, 0.5))) + inside + 1e-5);

  // Cada cor desvia um pouco diferente, como num prisma.
  float blur = mix(2.0, 14.0, smoothstep(0.2, 1.0, t)) * scale;
  vec3 color = vec3(
    blurred(p - outward * shift * 0.95, blur).r,
    blurred(p - outward * shift, blur).g,
    blurred(p - outward * shift * 1.05, blur).b
  );
  color = mix(vec3(dot(color, vec3(0.299, 0.587, 0.114))), color, 1.4);
  // O tom do centro garante a leitura dos ícones; a borda fica mais transparente.
  color = mix(color, mix(vec3(0.09), vec3(1.0), light), mix(0.22, 0.62, smoothstep(0.0, 1.0, t)));

  float facing = abs(dot(outward, normalize(vec2(-0.5, -0.8))));
  float rim = 1.0 - smoothstep(0.0, 1.6 * scale, inside);
  float glow = 1.0 - smoothstep(0.0, bezel * 0.5, inside);
  color += rim * mix(0.16, 0.75, facing * facing) + glow * glow * facing * facing * 0.16;
  color *= 1.0 - 0.1 * glow * (1.0 - facing);

  float alpha = smoothstep(0.0, 1.2, inside);
  result = vec4(clamp(color, 0.0, 1.0) * alpha, alpha);
}`;

type Uniform = 'size' | 'radius' | 'scale' | 'light';
interface Renderer {
  canvas: HTMLCanvasElement;
  gl: WebGL2RenderingContext;
  at: Record<Uniform, WebGLUniformLocation | null>;
}

let renderer: Renderer | null = null;

function createRenderer(): Renderer | null {
  const canvas = document.createElement('canvas');
  const gl = canvas.getContext('webgl2', { antialias: false, depth: false });
  if (!gl) return null;
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  // Suspender o PC ou atualizar o driver derruba o contexto; a próxima abertura cria outro.
  canvas.addEventListener('webglcontextlost', () => (renderer = null));
  const at = (name: Uniform) => gl.getUniformLocation(program, name);
  return { canvas, gl, at: { size: at('size'), radius: at('radius'), scale: at('scale'), light: at('light') } };
}

/** Compila o vidro antes da primeira abertura, que assim não espera por ele. */
export function prepareGlass() {
  renderer ??= createRenderer();
}

/** Põe o vidro no fundo do elemento, que precisa estar no centro da janela. Sem WebGL, vale o fundo do CSS. */
export function drawGlass(node: HTMLElement, { width, height, pixels }: Backdrop, tone: Tone) {
  prepareGlass();
  if (!renderer) return;
  const { canvas, gl, at } = renderer;
  const scale = width / innerWidth;
  canvas.width = Math.round(node.offsetWidth * scale);
  canvas.height = Math.round(node.offsetHeight * scale);
  gl.viewport(0, 0, canvas.width, canvas.height);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.uniform2f(at.size, canvas.width, canvas.height);
  gl.uniform1f(at.radius, Math.min(parseFloat(getComputedStyle(node).borderTopLeftRadius) * scale, canvas.width / 2, canvas.height / 2));
  gl.uniform1f(at.scale, scale);
  gl.uniform1f(at.light, tone === 'light' ? 1 : 0);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  node.prepend(canvas);
}
