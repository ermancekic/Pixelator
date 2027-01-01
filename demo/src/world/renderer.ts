import { Batch, type Program, type Target, type Uniforms, compile, makeTarget, makeTexture } from '../gl/gl';
import {
  BLUR_FS,
  BRIGHT_FS,
  FULL_VS,
  GROUND_FS,
  LIGHT_FS,
  LIGHT_VS,
  SCREEN_FS,
  SHADE_FS,
  SHADE_VS,
  SPRITE_FS,
  SPRITE_VS,
  WORLD_FS,
} from './shaders';

export const ATLAS = { width: 2048, height: 4096 };
/** Pixels from the first crystals of the frost to where the town surely stands: 60 of crystals and 5 steps of 12. */
const EDGE = 120;
type Color = readonly [number, number, number];

/** An area of the atlas. */
export interface Spot {
  u: number;
  v: number;
  width: number;
  height: number;
}
export interface Look {
  flip?: boolean;
  /** Upside down, as a reflection. */
  mirrored?: boolean;
  row?: number;
  /** How far lamps and windows are on, 0 to 1. */
  lamp?: number;
  sway?: number;
  /** A colored rim around the shape. */
  mark?: Color;
  /** Only the plan of the shape in this color. */
  plan?: Color;
  alpha?: number;
  /** Lies on the ground, so shadows fall on it. */
  flat?: boolean;
}
/** Everything the time of day and the weather decide. */
export interface Sky {
  ambient: Color;
  sun: Color;
  night: number;
  aurora: number;
  snow: number;
  wind: number;
  /** Where shadows fall, in pixels per pixel of height. */
  lean: [x: number, y: number];
}

/** Draws the town in art pixels: ground, shadows, sprites, lamps, sea and sky, then enlarged to the screen. */
export class Renderer {
  private readonly gl: WebGL2RenderingContext;
  /** The picture in art pixels, one more than fits so the camera can stand between two pixels. */
  width = 2;
  height = 2;
  /** Device pixels per art pixel. */
  private scale = 1;
  /** CSS pixels per art pixel. */
  unit = 1;
  readonly camera = { x: 0, y: 0 };
  /** Where the 64×64 waves of the current moment lie in the atlas. */
  sea: [number, number] = [0, 0];
  /** How far frost has opened the picture from its middle, 0 to 1. */
  frost = 0;
  private readonly atlas: WebGLTexture;
  private readonly palette: WebGLTexture;
  private readonly ground: WebGLTexture;
  private readonly programs: Record<
    'ground' | 'sprite' | 'shade' | 'light' | 'world' | 'bright' | 'blur' | 'screen',
    Program
  >;
  private readonly sprites: Batch;
  private readonly mirrors: Batch;
  private readonly shades: Batch;
  private readonly lights: Batch;
  private readonly empty: WebGLVertexArrayObject;
  private targets: Record<'scene' | 'mirror' | 'shade' | 'light' | 'picture' | 'glowA' | 'glowB', Target> | null = null;
  private world = { width: 1, height: 1 };

  constructor(readonly canvas: HTMLCanvasElement) {
    // Not opaque: where no frost has been yet, the page shows its own dark.
    const gl = canvas.getContext('webgl2', { antialias: false, depth: false });
    if (!gl) throw new Error('WebGL 2 is not available.');
    this.gl = gl;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    this.programs = {
      ground: compile(gl, FULL_VS, GROUND_FS),
      sprite: compile(gl, SPRITE_VS, SPRITE_FS),
      shade: compile(gl, SHADE_VS, SHADE_FS),
      light: compile(gl, LIGHT_VS, LIGHT_FS),
      world: compile(gl, FULL_VS, WORLD_FS),
      bright: compile(gl, FULL_VS, BRIGHT_FS),
      blur: compile(gl, FULL_VS, BLUR_FS),
      screen: compile(gl, FULL_VS, SCREEN_FS),
    };
    this.sprites = new Batch(gl, 16);
    this.mirrors = new Batch(gl, 16);
    this.shades = new Batch(gl, 12);
    this.lights = new Batch(gl, 8);
    this.empty = gl.createVertexArray()!;
    this.atlas = makeTexture(gl, gl.NEAREST);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8UI, ATLAS.width, ATLAS.height);
    this.palette = makeTexture(gl, gl.NEAREST);
    this.ground = makeTexture(gl, gl.NEAREST);
  }

  /** Fits the picture to the canvas; `pixel` is the size of an art pixel in CSS pixels. Returns whether anything changed. */
  resize(pixel: number): boolean {
    const { gl, canvas } = this;
    const ratio = Math.min(devicePixelRatio || 1, 3);
    const width = Math.max(2, Math.round(canvas.clientWidth * ratio));
    const height = Math.max(2, Math.round(canvas.clientHeight * ratio));
    // The picture never shows more than there is of the world.
    const least = Math.ceil(Math.max(width / this.world.width, height / this.world.height));
    const scale = Math.max(least, Math.round(pixel * ratio));
    if (this.targets && canvas.width === width && canvas.height === height && this.scale === scale) return false;
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    this.scale = scale;
    this.unit = scale / ratio;
    this.width = Math.ceil(width / scale) + 1;
    this.height = Math.ceil(height / scale) + 1;
    for (const old of Object.values(this.targets ?? {})) {
      gl.deleteTexture(old.tex);
      gl.deleteFramebuffer(old.fbo);
    }
    const target = (format: number, filter: number, divide = 1) =>
      makeTarget(gl, Math.ceil(this.width / divide), Math.ceil(this.height / divide), format, filter);
    this.targets = {
      scene: target(gl.RGBA8, gl.NEAREST),
      mirror: target(gl.RGBA8, gl.NEAREST),
      shade: target(gl.R8, gl.NEAREST),
      light: target(gl.RGBA8, gl.NEAREST),
      picture: target(gl.RGBA8, gl.LINEAR),
      glowA: target(gl.RGBA8, gl.LINEAR, 2),
      glowB: target(gl.RGBA8, gl.LINEAR, 2),
    };
    return true;
  }

  uploadIndices(x: number, y: number, width: number, height: number, pixels: Uint8Array): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, this.atlas);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, width, height, gl.RED_INTEGER, gl.UNSIGNED_BYTE, pixels);
  }
  /** Two bytes per pixel of the world: palette index and kind. */
  uploadGround(width: number, height: number, data: Uint8Array): void {
    const { gl } = this;
    this.world = { width, height };
    gl.bindTexture(gl.TEXTURE_2D, this.ground);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG8UI, width, height, 0, gl.RG_INTEGER, gl.UNSIGNED_BYTE, data);
  }
  /** One row of colors per look; the last one holds the glass of unlit lamps. */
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

  /** A sprite at (x, y) in world pixels; what is drawn later lies in front. */
  sprite(x: number, y: number, spot: Spot, look: Look = {}): void {
    const batch = look.mirrored ? this.mirrors : this.sprites;
    const at = batch.next();
    const d = batch.data;
    d[at] = x - this.left;
    d[at + 1] = y - this.top;
    d[at + 2] = spot.width;
    d[at + 3] = spot.height;
    d[at + 4] = spot.u;
    d[at + 5] = spot.v;
    d[at + 6] = look.flip ? -spot.width : spot.width;
    d[at + 7] = look.mirrored ? -spot.height : spot.height;
    d[at + 8] = look.row ?? 0;
    d[at + 9] = look.lamp ?? 0;
    d[at + 10] = look.sway ?? 0;
    d[at + 11] = look.plan ? 2 : look.mark ? 1 : look.flat ? -1 : 0;
    d[at + 12] = look.alpha ?? 1;
    const color = look.plan ?? look.mark;
    d[at + 13] = color?.[0] ?? 0;
    d[at + 14] = color?.[1] ?? 0;
    d[at + 15] = color?.[2] ?? 0;
  }
  /** The leaning shadow of a sprite whose lowest row stands on the ground. */
  shadow(x: number, y: number, spot: Spot, flip = false): void {
    const at = this.shades.next();
    this.shades.data.set(
      [
        x - this.left,
        y - this.top,
        spot.width,
        spot.height,
        spot.u,
        spot.v,
        flip ? -spot.width : spot.width,
        spot.height,
        0,
        0,
        0,
        0,
      ],
      at,
    );
  }
  /** The shadow of a building with this foot, reaching (dx, dy). */
  block(x: number, y: number, width: number, depth: number, dx: number, dy: number): void {
    const at = this.shades.next();
    this.shades.data.set([x - this.left, y - this.top, width, depth, 0, 0, 0, 0, dx, dy, 0, 0], at);
  }
  /** A pool of light, squeezed to the angle the ground is seen at, or round around the lamp itself. */
  light(x: number, y: number, radius: number, color: Color, strength: number, squeeze = 0.6): void {
    const [vx, vy] = [x - this.left, y - this.top];
    if (vx < -radius || vy < -radius || vx > this.width + radius || vy > this.height + radius) return;
    // Taking a place can replace the array, so it comes first.
    const at = this.lights.next();
    this.lights.data.set([vx, vy, radius, strength, ...color, squeeze], at);
  }

  /** The world pixel in the upper left corner. */
  get left(): number {
    return Math.floor(this.camera.x);
  }
  get top(): number {
    return Math.floor(this.camera.y);
  }

  /** How far a point of the picture is from its middle, where the frost starts; it grows slower up and down. */
  private away(x: number, y: number): number {
    return Math.hypot(x - this.width / 2, (y - this.height / 2) * 1.3);
  }
  /** Radius of the frost, which in the end has left the corners behind it. */
  private get front(): number {
    return this.frost * (this.away(0, 0) + EDGE);
  }
  /** Whether the frost has passed a point of the world. */
  thawed(x: number, y: number): boolean {
    return this.frost >= 1 || this.front - EDGE > this.away(x - this.left, y - this.top);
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
    if (program.uniforms.u_view) gl.uniform2f(program.uniforms.u_view, this.width, this.height);
    return program.uniforms;
  }
  private clear(target: Target): void {
    const { gl } = this;
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.fbo);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
  }
  private full(): void {
    this.gl.bindVertexArray(this.empty);
    this.gl.drawArrays(this.gl.TRIANGLES, 0, 3);
  }

  render(sky: Sky, time: number): void {
    const { gl, programs, targets } = this;
    if (!targets) return;
    const { scene, mirror, shade, light, picture, glowA, glowB } = targets;
    const paints = { u_atlas: this.atlas, u_palette: this.palette };

    this.clear(mirror);
    let u = this.bind(programs.sprite, mirror, paints);
    gl.uniform1f(u.u_time, time);
    this.mirrors.draw();

    u = this.bind(programs.ground, scene, { u_ground: this.ground, u_palette: this.palette });
    gl.uniform2f(u.u_cam, this.left, this.top);
    gl.uniform2f(u.u_world, this.world.width, this.world.height);
    this.full();
    u = this.bind(programs.sprite, scene, paints);
    gl.uniform1f(u.u_time, time);
    this.sprites.draw();

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    this.clear(shade);
    u = this.bind(programs.shade, shade, { u_atlas: this.atlas });
    gl.uniform2f(u.u_sun, ...sky.lean);
    gl.blendEquation(gl.MAX);
    this.shades.draw();
    gl.blendEquation(gl.FUNC_ADD);
    this.clear(light);
    u = this.bind(programs.light, light);
    gl.uniform2f(u.u_cam, this.left, this.top);
    this.lights.draw();
    gl.disable(gl.BLEND);

    u = this.bind(programs.world, picture, {
      u_scene: scene.tex,
      u_shade: shade.tex,
      u_light: light.tex,
      u_mirror: mirror.tex,
      ...paints,
    });
    gl.uniform2f(u.u_cam, this.left, this.top);
    gl.uniform4f(u.u_sea, ...this.sea, 0, 0);
    gl.uniform1f(u.u_time, time);
    gl.uniform1f(u.u_night, sky.night);
    gl.uniform1f(u.u_aurora, sky.aurora);
    gl.uniform1f(u.u_snow, sky.snow);
    gl.uniform1f(u.u_wind, sky.wind);
    gl.uniform3f(u.u_ambient, ...sky.ambient);
    gl.uniform3f(u.u_sun, ...sky.sun);
    this.full();

    u = this.bind(programs.bright, glowA, { u_image: picture.tex });
    gl.uniform2f(u.u_size, glowA.width, glowA.height);
    gl.uniform1f(u.u_night, sky.night);
    this.full();
    for (const spread of [1, 2, 3])
      for (const [from, to, x, y] of [
        [glowA, glowB, spread, 0],
        [glowB, glowA, 0, spread],
      ] as const) {
        u = this.bind(programs.blur, to, { u_image: from.tex });
        gl.uniform2f(u.u_size, to.width, to.height);
        gl.uniform2f(u.u_step, x / to.width, y / to.height);
        this.full();
      }

    u = this.bind(programs.screen, null, { u_image: picture.tex, u_bloom: glowA.tex, u_palette: this.palette });
    gl.uniform2f(u.u_screen, this.canvas.width, this.canvas.height);
    gl.uniform2f(u.u_rest, this.camera.x - this.left, this.camera.y - this.top);
    gl.uniform1f(u.u_scale, this.scale);
    gl.uniform1f(u.u_front, this.frost < 1 ? this.front : -1);
    gl.uniform1f(u.u_night, sky.night);
    this.full();
    gl.bindVertexArray(null);
  }
}
