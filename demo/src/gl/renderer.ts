import {
  BLUR_FS,
  BRIGHT_FS,
  DISC_FS,
  DISC_VS,
  FULL_VS,
  LIGHT_FS,
  LIGHT_VS,
  SCREEN_FS,
  SPRITE_FS,
  SPRITE_VS,
  WORLD_FS,
} from './shaders';

export const ATLAS_SIZE = 2048;
/** How a pixel reacts to the paint mask: scenery waits for paint, decor and backdrop do too but step back, actors always show color, water mirrors. */
export const enum Paint {
  Scenery = 0,
  Decor = 0.1,
  Backdrop = 0.25,
  Water = 0.5,
  Always = 1,
}
/** As sway: draws the bright rim of everything dangerous. */
export const DANGER = 100;

export interface Look {
  row?: number;
  paint?: number;
  flash?: number;
  sway?: number;
  rot?: number;
  mixRow?: number;
  mix?: number;
  alpha?: number;
}
export interface Frame {
  camX: number;
  camY: number;
  time: number;
  tint: [number, number, number];
  split: number;
  hurt: number;
  fade: number;
  haze: number;
}

interface Target {
  fbo: WebGLFramebuffer;
  tex: WebGLTexture;
  width: number;
  height: number;
}
type Uniforms = Record<string, WebGLUniformLocation>;
interface Program {
  program: WebGLProgram;
  uniforms: Uniforms;
}

/** A growing list of instance floats and the buffer it is drawn from. */
class Batch {
  data = new Float32Array(16 * 512);
  count = 0;
  readonly vao: WebGLVertexArrayObject;
  private readonly buffer: WebGLBuffer;
  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly stride: number,
  ) {
    this.vao = gl.createVertexArray()!;
    this.buffer = gl.createBuffer()!;
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    for (let i = 0; i < stride / 4; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 4, gl.FLOAT, false, stride * 4, i * 16);
      gl.vertexAttribDivisor(i, 1);
    }
    gl.bindVertexArray(null);
  }
  /** Offset of a fresh instance in data. */
  next(): number {
    const at = this.count++ * this.stride;
    if (at + this.stride > this.data.length) {
      const grown = new Float32Array(this.data.length * 2);
      grown.set(this.data);
      this.data = grown;
    }
    return at;
  }
  draw(): void {
    if (!this.count) return;
    const { gl } = this;
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.data.subarray(0, this.count * this.stride), gl.DYNAMIC_DRAW);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.count);
    this.count = 0;
  }
}

export class Renderer {
  readonly gl: WebGL2RenderingContext;
  /** Size of the pixel-art picture; the screen shows each of its pixels as a square of `scale` device pixels. */
  width = 480;
  height = 270;
  scale = 1;
  private readonly atlas: WebGLTexture;
  private readonly palette: WebGLTexture;
  private readonly programs: Record<'sprite' | 'disc' | 'light' | 'world' | 'bright' | 'blur' | 'screen', Program>;
  private readonly sprites: Batch;
  private readonly hud: Batch;
  private readonly lights: Batch;
  private readonly paint: Batch;
  private readonly rubber: Batch;
  private readonly empty: WebGLVertexArrayObject;
  private scene!: Target;
  private light!: Target;
  private picture!: Target;
  private glowA!: Target;
  private glowB!: Target;
  private readonly mask: Target;
  private target: Batch;

  constructor(
    readonly canvas: HTMLCanvasElement,
    readonly world: { width: number; height: number; water: number },
  ) {
    const gl = canvas.getContext('webgl2', {
      alpha: false,
      antialias: false,
      depth: false,
      powerPreference: 'high-performance',
    });
    if (!gl) throw new Error('WebGL 2 is not available.');
    this.gl = gl;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.disable(gl.DEPTH_TEST);
    this.programs = {
      sprite: this.compile(SPRITE_VS, SPRITE_FS),
      disc: this.compile(DISC_VS, DISC_FS),
      light: this.compile(LIGHT_VS, LIGHT_FS),
      world: this.compile(FULL_VS, WORLD_FS),
      bright: this.compile(FULL_VS, BRIGHT_FS),
      blur: this.compile(FULL_VS, BLUR_FS),
      screen: this.compile(FULL_VS, SCREEN_FS),
    };
    this.sprites = new Batch(gl, 16);
    this.hud = new Batch(gl, 16);
    this.lights = new Batch(gl, 8);
    this.paint = new Batch(gl, 4);
    this.rubber = new Batch(gl, 4);
    this.target = this.sprites;
    this.empty = gl.createVertexArray()!;
    this.atlas = this.texture(gl.NEAREST);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8UI, ATLAS_SIZE, ATLAS_SIZE, 0, gl.RED_INTEGER, gl.UNSIGNED_BYTE, null);
    this.palette = this.texture(gl.NEAREST);
    const max = gl.getParameter(gl.MAX_TEXTURE_SIZE) as number;
    const shrink = Math.max(2, Math.ceil(world.width / max));
    this.mask = this.createTarget(Math.ceil(world.width / shrink), Math.ceil(world.height / shrink), gl.R8, gl.LINEAR);
    this.resize();
  }

  private compile(vertex: string, fragment: string): Program {
    const { gl } = this;
    const program = gl.createProgram()!;
    for (const [type, source] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
        throw new Error(gl.getShaderInfoLog(shader) ?? 'Shader failed.');
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(program) ?? 'Program failed.');
    const uniforms: Uniforms = {};
    for (let i = 0; i < (gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS) as number); i++) {
      const { name } = gl.getActiveUniform(program, i)!;
      uniforms[name] = gl.getUniformLocation(program, name)!;
    }
    return { program, uniforms };
  }

  private texture(filter: number): WebGLTexture {
    const { gl } = this;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return texture;
  }

  private createTarget(width: number, height: number, format: number, filter: number): Target {
    const { gl } = this;
    const tex = this.texture(filter);
    gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
    const fbo = gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return { fbo, tex, width, height };
  }

  /** Fits the picture to the element with whole-number scaling; returns whether anything changed. */
  resize(): boolean {
    const { gl, canvas } = this;
    const ratio = Math.min(devicePixelRatio || 1, 3);
    const width = Math.max(2, Math.round(canvas.clientWidth * ratio));
    const height = Math.max(2, Math.round(canvas.clientHeight * ratio));
    if (canvas.width === width && canvas.height === height && this.scene) return false;
    canvas.width = width;
    canvas.height = height;
    this.scale = Math.max(1, Math.min(Math.round(height / 270), Math.floor(width / 238)));
    this.width = Math.ceil(width / this.scale);
    this.height = Math.ceil(height / this.scale);
    for (const old of [this.scene, this.light, this.picture, this.glowA, this.glowB])
      if (old) {
        gl.deleteTexture(old.tex);
        gl.deleteFramebuffer(old.fbo);
      }
    this.scene = this.createTarget(this.width, this.height, gl.RGBA8, gl.NEAREST);
    this.light = this.createTarget(this.width, this.height, gl.RGBA8, gl.NEAREST);
    this.picture = this.createTarget(this.width, this.height, gl.RGBA8, gl.LINEAR);
    this.glowA = this.createTarget(this.width >> 1, this.height >> 1, gl.RGBA8, gl.LINEAR);
    this.glowB = this.createTarget(this.width >> 1, this.height >> 1, gl.RGBA8, gl.LINEAR);
    return true;
  }

  uploadIndices(x: number, y: number, width: number, height: number, pixels: Uint8Array): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, this.atlas);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, width, height, gl.RED_INTEGER, gl.UNSIGNED_BYTE, pixels);
  }

  /** One row of colors per look: the project palette first, then recolored copies. */
  uploadPalettes(rows: string[][]): void {
    const { gl } = this;
    const width = rows[0].length;
    const bytes = new Uint8Array(width * rows.length * 4);
    rows.forEach((row, y) =>
      row.forEach((hex, x) =>
        bytes.set([1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)).concat(255), (y * width + x) * 4),
      ),
    );
    gl.bindTexture(gl.TEXTURE_2D, this.palette);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, rows.length, 0, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
  }

  /** Sprites after this call go into the world or on top of everything. */
  drawInto(layer: 'world' | 'hud'): void {
    this.target = layer === 'hud' ? this.hud : this.sprites;
  }

  /** Atlas area (u, v, w, h) at (x, y) in view pixels; mirrored when flip is set. */
  sprite(
    x: number,
    y: number,
    u: number,
    v: number,
    w: number,
    h: number,
    flip: boolean,
    look: Look = {},
    scaleX = 1,
    scaleY = 1,
  ): void {
    const at = this.target.next();
    const d = this.target.data;
    d[at] = x;
    d[at + 1] = y;
    d[at + 2] = w * scaleX;
    d[at + 3] = h * scaleY;
    d[at + 4] = u;
    d[at + 5] = v;
    d[at + 6] = flip ? -w : w;
    d[at + 7] = h;
    this.look(d, at, look);
  }

  rect(x: number, y: number, width: number, height: number, index: number, look: Look = {}): void {
    const at = this.target.next();
    const d = this.target.data;
    d[at] = x;
    d[at + 1] = y;
    d[at + 2] = width;
    d[at + 3] = height;
    d[at + 4] = index;
    d[at + 5] = 0;
    d[at + 6] = 0;
    d[at + 7] = 0;
    this.look(d, at, { ...look, sway: 0 });
  }

  private look(d: Float32Array, at: number, look: Look): void {
    d[at + 8] = look.row ?? 0;
    d[at + 9] = look.paint ?? Paint.Scenery;
    d[at + 10] = look.flash ?? 0;
    d[at + 11] = look.sway ?? 0;
    d[at + 12] = look.rot ?? 0;
    d[at + 13] = look.mixRow ?? 0;
    d[at + 14] = look.mix ?? 0;
    d[at + 15] = look.alpha ?? 1;
  }

  glow(x: number, y: number, radius: number, color: readonly [number, number, number], strength = 1): void {
    const at = this.lights.next();
    this.lights.data.set([x, y, radius, strength, color[0], color[1], color[2], 1], at);
  }

  /** Adds or rubs out color on the world mask. */
  disc(x: number, y: number, radius: number, seed: number, erase: boolean): void {
    const batch = erase ? this.rubber : this.paint;
    batch.data.set([x, y, radius, seed], batch.next());
  }

  fillMask(value: 0 | 1): void {
    const { gl } = this;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mask.fbo);
    gl.clearColor(value, value, value, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
  }

  private bind(program: Program, target: Target | null, textures: Record<string, WebGLTexture> = {}): Uniforms {
    const { gl } = this;
    gl.useProgram(program.program);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target?.fbo ?? null);
    gl.viewport(0, 0, target?.width ?? this.canvas.width, target?.height ?? this.canvas.height);
    Object.entries(textures).forEach(([name, texture], unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.uniform1i(program.uniforms[name], unit);
    });
    gl.activeTexture(gl.TEXTURE0);
    return program.uniforms;
  }

  private full(): void {
    this.gl.bindVertexArray(this.empty);
    this.gl.drawArrays(this.gl.TRIANGLES, 0, 3);
  }

  private drawSprites(batch: Batch, target: Target, time: number): void {
    const u = this.bind(this.programs.sprite, target, { u_atlas: this.atlas, u_palette: this.palette });
    this.gl.uniform2f(u.u_view, this.width, this.height);
    if (u.u_time) this.gl.uniform1f(u.u_time, time);
    batch.draw();
  }

  render(frame: Frame): void {
    const { gl, programs } = this;
    if (this.paint.count || this.rubber.count) {
      const u = this.bind(programs.disc, this.mask);
      gl.uniform2f(u.u_world, this.world.width, this.world.height);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.uniform1f(u.u_erase, 1);
      gl.blendEquation(gl.MIN);
      this.rubber.draw();
      gl.uniform1f(u.u_erase, 0);
      gl.blendEquation(gl.MAX);
      this.paint.draw();
      gl.blendEquation(gl.FUNC_ADD);
      gl.disable(gl.BLEND);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.scene.fbo);
    gl.clearColor(0.055, 0.078, 0.086, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    this.drawSprites(this.sprites, this.scene, frame.time);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.light.fbo);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (this.lights.count) {
      const u = this.bind(programs.light, this.light);
      gl.uniform2f(u.u_view, this.width, this.height);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      this.lights.draw();
      gl.disable(gl.BLEND);
    }
    let u = this.bind(programs.world, this.picture, {
      u_scene: this.scene.tex,
      u_mask: this.mask.tex,
      u_light: this.light.tex,
    });
    gl.uniform2f(u.u_view, this.width, this.height);
    gl.uniform2f(u.u_cam, frame.camX, frame.camY);
    gl.uniform2f(u.u_world, this.world.width, this.world.height);
    gl.uniform1f(u.u_time, frame.time);
    gl.uniform1f(u.u_water, this.world.water);
    gl.uniform1f(u.u_haze, frame.haze);
    gl.uniform3fv(u.u_tint, frame.tint);
    this.full();
    this.bind(programs.bright, this.glowA, { u_image: this.picture.tex });
    this.full();
    for (const spread of [1, 2]) {
      u = this.bind(programs.blur, this.glowB, { u_image: this.glowA.tex });
      gl.uniform2f(u.u_step, spread / this.glowA.width, 0);
      this.full();
      u = this.bind(programs.blur, this.glowA, { u_image: this.glowB.tex });
      gl.uniform2f(u.u_step, 0, spread / this.glowA.height);
      this.full();
    }
    this.drawSprites(this.hud, this.picture, frame.time);
    u = this.bind(programs.screen, null, { u_image: this.picture.tex, u_bloom: this.glowA.tex });
    gl.uniform2f(u.u_view, this.width, this.height);
    gl.uniform2f(u.u_screen, this.canvas.width, this.canvas.height);
    gl.uniform1f(u.u_scale, this.scale);
    gl.uniform1f(u.u_split, frame.split);
    gl.uniform1f(u.u_hurt, frame.hurt);
    gl.uniform1f(u.u_fade, frame.fade);
    this.full();
    gl.bindVertexArray(null);
  }
}
