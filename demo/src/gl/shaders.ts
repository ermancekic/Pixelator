const HEAD = '#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp usampler2D;\n';
const BAYER =
  'float bayer(ivec2 p){int x=p.x&3,y=p.y&3;int m[16]=int[16](0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5);return (float(m[y*4+x])+.5)/16.;}\n';

/** Sprites: palette indices from the atlas, colors from a palette row. Alpha of the target says how the pixel is painted. */
export const SPRITE_VS =
  HEAD +
  `
layout(location=0) in vec4 a_dest;   // x, y, width, height in view pixels
layout(location=1) in vec4 a_src;    // atlas x, y, width, height; width < 0 mirrors; width 0 fills with index x
layout(location=2) in vec4 a_look;   // palette row, paint flag, flash, sway
layout(location=3) in vec4 a_more;   // rotation, second palette row, share of it, opacity
uniform vec2 u_view;
out vec2 v_src; flat out vec4 v_atlas; flat out vec4 v_look; flat out vec4 v_more;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  float pad = a_look.w != 0. ? 3. : 0.;
  vec2 size = a_dest.zw + vec2(pad * 2., 0.);
  vec2 local = (c - .5) * size;
  float s = sin(a_more.x), k = cos(a_more.x);
  vec2 p = a_dest.xy + a_dest.zw * .5 + vec2(local.x * k - local.y * s, local.x * s + local.y * k);
  gl_Position = vec4(p / u_view * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
  v_src = c * (vec2(abs(a_src.z), a_src.w) + vec2(pad * 2., 0.)) - vec2(pad, 0.); v_atlas = a_src; v_look = a_look; v_more = a_more;
}`;

export const SPRITE_FS =
  HEAD +
  BAYER +
  `
in vec2 v_src; flat in vec4 v_atlas; flat in vec4 v_look; flat in vec4 v_more;
uniform usampler2D u_atlas; uniform sampler2D u_palette; uniform float u_time;
out vec4 o_color;
float hash(vec2 p){ return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453); }
uint pick(ivec2 p, ivec2 size){
  if (p.x < 0 || p.y < 0 || p.x >= size.x || p.y >= size.y) return 0u;
  if (v_atlas.z < 0.) p.x = size.x - 1 - p.x;
  return texelFetch(u_atlas, ivec2(v_atlas.xy) + p, 0).r;
}
float blob(vec2 p){ vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
void main(){
  uint index;
  if (v_atlas.z == 0.) index = uint(v_atlas.x);
  else {
    ivec2 size = ivec2(abs(v_atlas.z), v_atlas.w); ivec2 p = ivec2(floor(v_src));
    bool danger = v_look.w > 50.;
    if (v_look.w != 0. && !danger) { float lift = 1. - (float(p.y) + .5) / float(size.y); p.x += int(round(v_look.w * lift * lift)); }
    index = pick(p, size);
    // Everything that hurts carries a bright rim around its dark outline.
    if (index == 0u && danger) {
      if ((pick(p + ivec2(1, 0), size) | pick(p - ivec2(1, 0), size) | pick(p + ivec2(0, 1), size) | pick(p - ivec2(0, 1), size)) == 0u) discard;
      o_color = vec4(1., .95, .8, v_look.y); return;
    }
  }
  if (index == 0u) discard;
  if (v_more.w < 1. && bayer(ivec2(gl_FragCoord.xy)) >= v_more.w) discard;
  float row = v_look.x;
  if (v_more.z > 0. && blob(floor(v_src) / 9. + 3.) * .7 + blob(floor(v_src) / 4.) * .3 < v_more.z) row = v_more.y;
  vec3 color = texelFetch(u_palette, ivec2(int(index), int(row)), 0).rgb;
  o_color = vec4(mix(color, vec3(1.), v_look.z), v_look.y);
}`;

/** Paint and rubber on the world mask: a wobbly disc that only ever adds (paint) or removes (eraser). */
export const DISC_VS =
  HEAD +
  `
layout(location=0) in vec4 a_disc;   // x, y, radius, seed in world pixels
uniform vec2 u_world; out vec2 v_p; flat out float v_radius; flat out float v_seed;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
  v_p = c * (a_disc.z * 1.25 + 4.); v_radius = a_disc.z; v_seed = a_disc.w;
  gl_Position = vec4((a_disc.xy + v_p) / u_world * 2. - 1., 0., 1.);
}`;
export const DISC_FS =
  HEAD +
  `
in vec2 v_p; flat in float v_radius; flat in float v_seed; uniform float u_erase; out vec4 o_color;
void main(){
  float a = atan(v_p.y, v_p.x);
  float edge = v_radius * (1. + .07 * sin(a * 5. + v_seed) + .05 * sin(a * 9. - v_seed * 1.7) + .04 * sin(a * 14. + v_seed * 3.1));
  float v = clamp((edge - length(v_p)) / 5. + .5, 0., 1.);
  o_color = vec4(u_erase > .5 ? 1. - v : v);
}`;

/** Soft round lights in dithered steps. */
export const LIGHT_VS =
  HEAD +
  `
layout(location=0) in vec4 a_light;  // x, y, radius, strength in view pixels
layout(location=1) in vec4 a_color;
uniform vec2 u_view; out vec2 v_p; flat out vec4 v_color;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.; v_p = c; v_color = vec4(a_color.rgb, a_light.w);
  gl_Position = vec4((a_light.xy + c * a_light.z) / u_view * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
}`;
export const LIGHT_FS =
  HEAD +
  BAYER +
  `
in vec2 v_p; flat in vec4 v_color; out vec4 o_color;
void main(){
  float d = 1. - length(v_p); if (d <= 0.) discard;
  float v = floor(d * d * 6. + bayer(ivec2(gl_FragCoord.xy))) / 6.;
  o_color = vec4(v_color.rgb * v * v_color.a, 1.);
}`;

export const FULL_VS =
  HEAD +
  `
out vec2 v_uv; void main(){ vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.; v_uv = c; gl_Position = vec4(c * 2. - 1., 0., 1.); }`;

/** Joins color, unpainted slate, water reflections and light. */
export const WORLD_FS =
  HEAD +
  BAYER +
  `
in vec2 v_uv; out vec4 o_color;
uniform sampler2D u_scene, u_mask, u_light; uniform vec2 u_view, u_cam, u_world; uniform float u_time, u_water, u_haze; uniform vec3 u_tint;
vec3 slate(vec3 c){
  float l = dot(c, vec3(.3, .55, .15));
  l = floor(clamp(l * 1.05, 0., 1.) * 9. + .5) / 9.;
  return mix(vec3(.105, .115, .165), vec3(.80, .82, .87), pow(l, 1.15));
}
float paintAt(vec2 world){ return texture(u_mask, world / u_world).r; }
/** Backdrop and decoration step back behind haze, so what the player acts on keeps the strongest colors. */
vec3 look(vec4 s, float m){
  if (s.a > .9) return s.rgb;
  float back = (s.a > .2 && s.a < .3 ? .36 : s.a > .05 && s.a < .2 ? .15 : 0.) * u_haze;
  if (m <= .5) return mix(slate(s.rgb), vec3(.235, .245, .32), back * 1.5);
  vec3 c = s.rgb * u_tint; return mix(mix(c, vec3(dot(c, vec3(.3, .55, .15))), back * .3), vec3(.37, .23, .5), back);
}
void main(){
  vec2 px = vec2(gl_FragCoord.x, u_view.y - gl_FragCoord.y); vec2 world = floor(px) + u_cam;
  ivec2 at = ivec2(gl_FragCoord.xy);
  vec4 s = texelFetch(u_scene, at, 0); float m = paintAt(world);
  vec3 color; vec3 light = texelFetch(u_light, at, 0).rgb;
  if (s.a > .4 && s.a < .6) {
    float depth = world.y - u_water;
    float wave = sin(world.y * .55 - u_time * 2.6) * (1. + depth * .06) + sin(world.y * .21 + world.x * .03 + u_time * 1.3) * 1.5;
    vec2 mirrored = vec2(px.x + round(wave), u_water - u_cam.y - depth * 1.15 - 1.);
    ivec2 from = ivec2(clamp(mirrored.x, 0., u_view.x - 1.), clamp(u_view.y - mirrored.y, 0., u_view.y - 1.));
    vec4 r = texelFetch(u_scene, from, 0); float rm = paintAt(vec2(from.x, mirrored.y) + u_cam);
    color = look(r, rm);
    vec3 deep = m > .5 ? vec3(.11, .16, .37) * u_tint : vec3(.12, .13, .19);
    color = mix(color, deep, clamp(.28 + depth * .014, 0., .82));
    float glint = step(.965, sin(world.x * .13 + floor(depth / 3.) * 2.4 + u_time * .9) * sin(world.x * .037 - u_time * .5 + floor(depth / 3.)));
    color += glint * .28 * exp(-depth * .03) * (mod(floor(depth), 3.) < 1. ? 1. : 0.);
    if (depth < 1.) color = m > .5 ? vec3(.76, .96, .96) * u_tint : vec3(.72, .74, .8);
    light += texelFetch(u_light, from, 0).rgb * .5;
  } else color = look(s, m);
  // Wet rim where paint meets the unpainted world.
  float rim = smoothstep(.16, .0, abs(m - .5));
  if (s.a < .9 && m > .02 && m < .98) color = mix(color, vec3(1., .96, .86), rim * .55);
  color = color * (1. + light * .8) + light * .2;
  o_color = vec4(color, 1.);
}`;

export const BRIGHT_FS =
  HEAD +
  `
in vec2 v_uv; uniform sampler2D u_image; out vec4 o_color;
void main(){ vec3 c = texture(u_image, v_uv).rgb; float l = max(c.r, max(c.g, c.b)); o_color = vec4(c * smoothstep(.86, 1.1, l), 1.); }`;
export const BLUR_FS =
  HEAD +
  `
in vec2 v_uv; uniform sampler2D u_image; uniform vec2 u_step; out vec4 o_color;
void main(){ vec3 c = texture(u_image, v_uv).rgb * .227;
  c += (texture(u_image, v_uv + u_step * 1.385).rgb + texture(u_image, v_uv - u_step * 1.385).rgb) * .316;
  c += (texture(u_image, v_uv + u_step * 3.231).rgb + texture(u_image, v_uv - u_step * 3.231).rgb) * .0705;
  o_color = vec4(c, 1.); }`;
/** Integer upscale to the screen, bloom, vignette and the red flash of a hit. */
export const SCREEN_FS =
  HEAD +
  `
in vec2 v_uv; uniform sampler2D u_image, u_bloom; uniform vec2 u_view, u_screen; uniform float u_scale, u_split, u_hurt, u_fade; out vec4 o_color;
vec3 at(vec2 p){ return texelFetch(u_image, ivec2(clamp(p, vec2(0.), u_view - 1.)), 0).rgb; }
void main(){
  vec2 p = vec2(gl_FragCoord.x, gl_FragCoord.y - (u_screen.y - u_view.y * u_scale)) / u_scale;
  vec3 c = u_split > 0. ? vec3(at(p + vec2(u_split, 0.)).r, at(p).g, at(p - vec2(u_split, 0.)).b) : at(p);
  c += texture(u_bloom, p / u_view).rgb * .34;
  vec2 q = gl_FragCoord.xy / u_screen - .5; float v = dot(q, q);
  c *= 1. - v * .42; c = mix(c, vec3(.9, .16, .3), clamp(v * 1.6, 0., 1.) * u_hurt);
  o_color = vec4(mix(c, vec3(.055, .078, .086), u_fade), 1.);
}`;
