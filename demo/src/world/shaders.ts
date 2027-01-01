/** Shaders of the town. The scene keeps palette colors; its alpha says what a pixel is (see KIND). */
const HEAD = '#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp usampler2D;\n';
const BAYER =
  'float bayer(ivec2 p){int x=p.x&3,y=p.y&3;int m[16]=int[16](0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5);return (float(m[y*4+x])+.5)/16.;}\n';
const NOISE = `
float hash(vec2 p){ p = fract(p * vec2(.1031, .1030)); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x); }
float noise(vec2 p){ vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
`;
const FULL = `
void main(){ vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.; gl_Position = vec4(c * 2. - 1., 0., 1.); }`;
export const FULL_VS = HEAD + FULL;

/** The ground of the world: one texture with a palette index and a kind per pixel (128 and up: water, by its distance to land). */
export const GROUND_FS =
  HEAD +
  `
uniform usampler2D u_ground; uniform sampler2D u_palette; uniform vec2 u_view, u_cam, u_world; out vec4 o_color;
void main(){
  vec2 px = vec2(gl_FragCoord.x, u_view.y - gl_FragCoord.y);
  ivec2 at = ivec2(clamp(floor(px) + u_cam, vec2(0.), u_world - 1.));
  uvec2 g = texelFetch(u_ground, at, 0).rg;
  o_color = g.g >= 128u ? vec4(float(g.g - 128u) / 127., 0., 0., 0.) : vec4(texelFetch(u_palette, ivec2(int(g.r), 0), 0).rgb, g.g == 1u ? .3 : .25);
}`;

/** Sprites: indices from the atlas, colors from a palette row. */
export const SPRITE_VS =
  HEAD +
  `
layout(location=0) in vec4 a_dest;   // x, y, width, height in view pixels
layout(location=1) in vec4 a_src;    // atlas x, y, width, height; negative sizes mirror
layout(location=2) in vec4 a_look;   // palette row, light 0..1, sway in pixels, mode (-1 lies on the ground)
layout(location=3) in vec4 a_more;   // opacity, or how far a plan has grown; color of the mark or plan
uniform vec2 u_view;
out vec2 v_src; flat out vec4 v_atlas; flat out vec4 v_look; flat out vec4 v_more;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  float pad = a_look.w > .5 || a_look.z != 0. ? 3. : 0.;
  vec2 p = a_dest.xy - pad + c * (a_dest.zw + pad * 2.);
  gl_Position = vec4(p / u_view * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
  v_src = c * (abs(a_src.zw) + pad * 2.) - pad; v_atlas = a_src; v_look = a_look; v_more = a_more;
}`;
export const SPRITE_FS =
  HEAD +
  BAYER +
  `
in vec2 v_src; flat in vec4 v_atlas; flat in vec4 v_look; flat in vec4 v_more;
uniform usampler2D u_atlas; uniform sampler2D u_palette; uniform float u_time; out vec4 o_color;
uint pick(ivec2 p, ivec2 size){
  if (p.x < 0 || p.y < 0 || p.x >= size.x || p.y >= size.y) return 0u;
  if (v_atlas.z < 0.) p.x = size.x - 1 - p.x;
  if (v_atlas.w < 0.) p.y = size.y - 1 - p.y;
  return texelFetch(u_atlas, ivec2(v_atlas.xy) + p, 0).r;
}
void main(){
  ivec2 size = ivec2(abs(v_atlas.zw)); ivec2 p = ivec2(floor(v_src));
  if (v_look.z != 0.) { float lift = 1. - (float(p.y) + .5) / float(size.y); p.x += int(round(v_look.z * lift * lift)); }
  uint index = pick(p, size);
  if (v_look.w > .5) {
    // A mark around the shape (1), or the plan of something not drawn yet (2).
    bool rim = index == 0u && (pick(p + ivec2(1, 0), size) | pick(p - ivec2(1, 0), size) | pick(p + ivec2(0, 1), size) | pick(p - ivec2(0, 1), size)) != 0u;
    if (v_look.w > 1.5) {
      // A plan grows out of the ground.
      if (float(size.y - p.y) > v_more.x * float(size.y + 1)) discard;
      if (!rim && (index == 0u || (p.x + p.y) % 6 != 0)) discard;
      if (rim && (p.x + p.y + int(u_time * 9.)) % 6 < 2) discard;
      o_color = vec4(v_more.yzw, .75); return;
    }
    if (rim) { o_color = vec4(v_more.yzw, 1.); return; }
  }
  if (index == 0u || (v_more.x < 1. && bayer(ivec2(gl_FragCoord.xy)) >= v_more.x)) discard;
  bool light = index >= 31u;
  vec3 color = texelFetch(u_palette, ivec2(int(index), int(v_look.x)), 0).rgb;
  // The last palette row holds the glass that lamps and windows are while they are off.
  if (light) color = mix(texelFetch(u_palette, ivec2(int(index), textureSize(u_palette, 0).y - 1), 0).rgb, color, v_look.y);
  o_color = vec4(color, light ? .5 + .5 * v_look.y : v_look.w < 0. ? .25 : .5);
}`;

/** Shadows on the ground: the leaning shape of a sprite, or the swept foot of a building. */
export const SHADE_VS =
  HEAD +
  `
layout(location=0) in vec4 a_dest;   // x, y, width, height
layout(location=1) in vec4 a_src;    // atlas area; width 0: a building
layout(location=2) in vec4 a_more;   // for a building: how far its shadow reaches (x, y)
uniform vec2 u_view, u_sun; out vec2 v_src; flat out vec4 v_atlas; flat out vec4 v_dest; flat out vec4 v_more; out vec2 v_p;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1); vec2 p;
  if (a_src.z == 0.) {
    vec2 lo = min(a_dest.xy, a_dest.xy + a_more.xy), hi = max(a_dest.xy + a_dest.zw, a_dest.xy + a_dest.zw + a_more.xy);
    p = mix(lo, hi, c);
  } else {
    float high = (1. - c.y) * a_dest.w;
    p = vec2(a_dest.x + c.x * a_dest.z + high * u_sun.x, a_dest.y + a_dest.w + high * u_sun.y);
  }
  v_p = p; v_src = c * abs(a_src.zw); v_atlas = a_src; v_dest = a_dest; v_more = a_more;
  gl_Position = vec4(p / u_view * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
}`;
export const SHADE_FS =
  HEAD +
  `
in vec2 v_src; in vec2 v_p; flat in vec4 v_atlas; flat in vec4 v_dest; flat in vec4 v_more; uniform usampler2D u_atlas; out vec4 o_color;
void main(){
  if (v_atlas.z == 0.) {
    // Inside if some step along the shadow lands in the foot: the overlap of both intervals.
    vec2 p = floor(v_p) + .5, far = v_more.xy + vec2(equal(v_more.xy, vec2(0.))) * .001;
    vec2 a = (p - v_dest.xy) / far, b = (p - v_dest.xy - v_dest.zw) / far;
    vec2 lo = min(a, b), hi = max(a, b);
    if (max(max(lo.x, lo.y), 0.) > min(min(hi.x, hi.y), 1.)) discard;
    o_color = vec4(1.); return;
  }
  ivec2 size = ivec2(abs(v_atlas.zw)), p = ivec2(floor(v_src));
  if (p.x < 0 || p.y < 0 || p.x >= size.x || p.y >= size.y) discard;
  if (v_atlas.z < 0.) p.x = size.x - 1 - p.x;
  if (texelFetch(u_atlas, ivec2(v_atlas.xy) + p, 0).r == 0u) discard;
  o_color = vec4(1.);
}`;

/** Light on the ground and around lamps in dithered steps; a negative squeeze is the turning beam of the lighthouse. */
export const LIGHT_VS =
  HEAD +
  `
layout(location=0) in vec4 a_light;  // x, y, radius, strength
layout(location=1) in vec4 a_color;  // color, squeeze (or minus the angle of a beam)
uniform vec2 u_view; out vec2 v_p; flat out vec4 v_color; flat out float v_strength;
void main(){
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.; float squeeze = a_color.w < 0. ? .55 : a_color.w;
  v_p = c; v_color = a_color; v_strength = a_light.w;
  gl_Position = vec4((a_light.xy + c * vec2(a_light.z, a_light.z * squeeze)) / u_view * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
}`;
export const LIGHT_FS =
  HEAD +
  BAYER +
  `
in vec2 v_p; flat in vec4 v_color; flat in float v_strength; uniform vec2 u_view, u_cam; out vec4 o_color;
void main(){
  // The dither belongs to the ground: bound to the screen, every pool of light would shimmer while the camera moves.
  ivec2 w = ivec2(floor(vec2(gl_FragCoord.x, u_view.y - gl_FragCoord.y)) + u_cam);
  float r = length(v_p); if (r >= 1.) discard;
  float v = (1. - r) * (1. - r);
  if (v_color.w < 0.) { float a = abs(mod(atan(v_p.y, v_p.x) + v_color.w + 9.42478, 6.28319) - 3.14159); v = smoothstep(.15, .02, a) * (1. - r) * smoothstep(.0, .05, r); }
  v = floor(v * 7. + bayer(w)) / 7.;
  // The beam also hangs in the air, which alpha carries.
  o_color = vec4(v_color.rgb * v * v_strength, v_color.w < 0. ? v * v_strength : 0.);
}`;

/** Joins everything: sunlight and shadow, lamps, the sea with its reflections, northern lights and snowfall. */
export const WORLD_FS =
  HEAD +
  BAYER +
  NOISE +
  `
uniform sampler2D u_scene, u_shade, u_light, u_mirror, u_palette; uniform usampler2D u_atlas;
uniform vec2 u_view, u_cam; uniform vec4 u_sea; uniform float u_time, u_night, u_aurora, u_snow, u_wind; uniform vec3 u_ambient, u_sun; out vec4 o_color;
vec3 pal(int i){ return texelFetch(u_palette, ivec2(i, 0), 0).rgb; }
/** Northern lights: sharp curtains in the sea, and with a low edge only a wide soft glow on the snow. */
vec3 aurora(vec2 w, float edge){
  float bend = noise(vec2(w.x * .0021 - u_time * .021, w.y * .0034 + u_time * .012));
  float wave = noise(vec2(w.x * .0042 + bend * 2.6 + u_time * .02, w.y * .0011 - u_time * .017));
  float band = pow(1. - abs(wave * 2. - 1.), edge);
  float rays = .55 + .45 * noise(vec2(w.x * .06 + bend * 9., u_time * .35));
  return mix(vec3(.08, .95, .55), vec3(.45, .28, 1.), smoothstep(.35, .75, noise(w * .0028 + u_time * .015))) * band * rays;
}
vec3 steps(vec3 v, float n, float d){ return floor(v * n + d) / n; }
void main(){
  ivec2 at = ivec2(gl_FragCoord.xy); vec2 px = vec2(gl_FragCoord.x, u_view.y - gl_FragCoord.y); vec2 w = floor(px) + u_cam;
  vec4 s = texelFetch(u_scene, at, 0); vec4 glow = texelFetch(u_light, at, 0); vec3 lamp = glow.rgb; float d = bayer(ivec2(w));
  float cloud = smoothstep(.56, .66, noise((w + vec2(u_time * 7., u_time * 2.5)) * vec2(.0052, .0085)) + (d - .5) * .06) * (1. - u_night) * .55;
  vec3 north = u_aurora > 0. ? steps(aurora(w, s.a < .12 || s.a > .28 && s.a < .4 ? 5. : 1.6) * u_aurora, 7., d) : vec3(0.);
  vec3 color;
  if (s.a < .12) {
    float far = s.r * 127.;
    vec2 q = mod(w + vec2(floor(u_time * 3.), floor(u_time * 1.3)), 64.);
    int index = int(texelFetch(u_atlas, ivec2(u_sea.xy + q), 0).r);
    float wet = noise(w * .06 + 4.) * 9.;
    vec3 base = pal(index);
    base = mix(mix(pal(10), base, .45), base, smoothstep(4., 20., far + wet + (d - .5) * 5.));
    base = mix(base, pal(8), smoothstep(50., 127., far + (d - .5) * 14.) * .5);
    float wob = sin(w.y * .52 + u_time * 2.3) * 1.3 + sin(w.y * .19 - u_time * 1.1 + w.x * .02) * 1.7;
    ivec2 from = ivec2(clamp(gl_FragCoord.x + round(wob), 0., u_view.x - 1.), at.y);
    vec4 m = texelFetch(u_mirror, from, 0); float shine = max(0., m.a - .5) * 2.;
    vec3 lit = u_ambient + u_sun * (1. - cloud);
    color = base * lit;
    if (m.a > 0.) color = mix(color, m.rgb * mix(lit * .78, vec3(1.), shine), .55 + .3 * shine);
    float glitter = step(.58, noise(vec2(w.x * .11 + u_time * .5, w.y * .62 - u_time * .8)));
    color += texelFetch(u_light, from, 0).rgb * (.16 + .5 * glitter) + north * (.25 + .75 * glitter);
    color += u_sun * step(.985, noise(vec2(w.x * .21 - u_time * .7, w.y * .9 + u_time * .4))) * .5;
    // Waves run up the shore: a thin line of foam that breathes, and a wet rim.
    float swell = far - 3.2 - 2.2 * sin(u_time * .75 + noise(w * .035) * 9.);
    float foam = step(abs(swell), .75) * step(.38, noise(w * .19 + u_time * .16)) + step(far, 1.1) * .8;
    color = mix(color, mix(pal(11), pal(7), .5) * lit, clamp(foam, 0., 1.) * .85);
  } else {
    bool ground = s.a < .4; float e = clamp((s.a - .5) * 2., 0., 1.);
    float shade = ground ? max(texelFetch(u_shade, at, 0).r, cloud) : cloud * .7;
    vec3 lit = s.rgb * (u_ambient + u_sun * (1. - shade)) + s.rgb * lamp * 1.15 + s.rgb * north * (ground ? .2 : .12);
    if (ground && s.a > .28) {
      // Polished ice mirrors the sky.
      lit += (north * .5 + u_sun * .12 * step(.93, noise(w * vec2(.05, .4) + u_cam * .01)));
      vec4 m = texelFetch(u_mirror, at, 0); if (m.a > 0.) lit = mix(lit, m.rgb * (u_ambient + u_sun), .3);
    }
    // Fresh snow glints in the sun and in the light of lamps.
    if (ground && min(s.r, s.g) > .85) lit += step(.9985, hash(w)) * step(.55, sin(u_time * 2.2 + hash(w + 7.) * 40.)) * (u_sun * .6 + lamp * .5);
    color = mix(lit, s.rgb * 1.06, e);
  }
  color += vec3(.5, .74, .9) * glow.a * .42;
  if (u_snow > 0.) {
    // Falling snow lies between the eye and the town: a little haze, and flakes in four depths.
    vec3 sky = u_ambient + u_sun;
    color = mix(color, sky * vec3(.8, .86, .95) + lamp * .25, .16 * u_snow);
    vec3 flake = max(sky, vec3(.52, .6, .84)) + lamp * .5;
    for (int i = 0; i < 4; i++) {
      float k = float(i), size = 13. + k * 6.; vec2 p = px + u_cam * (.6 + k * .2);
      p += vec2(-u_time * (8. + k * 8.) * u_wind, -u_time * (18. + k * 13.)); vec2 cell = floor(p / size), f = floor(mod(p, size));
      float r = hash(cell + k * 17.3); if (r > u_snow * .8) continue;
      vec2 c = floor(vec2(hash(cell + 3.7), hash(cell + 8.1)) * (size - 5.)) + 2.; c.x += floor(sin(u_time * 1.3 + r * 40.) * 1.6);
      vec2 o = f - c; float big = k > 1.5 ? 2. : 1.;
      if (o.x >= 0. && o.y >= 0. && o.x < big && o.y < big) color = mix(color, flake, .5 + k * .14);
    }
  }
  o_color = vec4(color, 1.);
}`;

export const BRIGHT_FS =
  HEAD +
  `
uniform sampler2D u_image; uniform vec2 u_size; uniform float u_night; out vec4 o_color;
void main(){ vec3 c = texture(u_image, gl_FragCoord.xy / u_size).rgb; float l = max(c.r, max(c.g, c.b));
  o_color = vec4(c * smoothstep(mix(1.02, .62, u_night), mix(1.3, 1., u_night), l), 1.); }`;
export const BLUR_FS =
  HEAD +
  `
uniform sampler2D u_image; uniform vec2 u_size, u_step; out vec4 o_color;
void main(){ vec2 uv = gl_FragCoord.xy / u_size; vec3 c = texture(u_image, uv).rgb * .227;
  c += (texture(u_image, uv + u_step * 1.385).rgb + texture(u_image, uv - u_step * 1.385).rgb) * .316;
  c += (texture(u_image, uv + u_step * 3.231).rgb + texture(u_image, uv - u_step * 3.231).rgb) * .0705;
  o_color = vec4(c, 1.); }`;
/** Whole art pixels on the screen; only the camera moves between them. Until frost has opened the picture, the page shows through. */
export const SCREEN_FS =
  HEAD +
  BAYER +
  NOISE +
  `
uniform sampler2D u_image, u_bloom, u_palette; uniform vec2 u_view, u_screen, u_rest; uniform float u_scale, u_night, u_front; out vec4 o_color;
const int FROST[4] = int[4](2, 3, 4, 7);
void main(){
  vec2 p = vec2(gl_FragCoord.x, u_screen.y - gl_FragCoord.y) / u_scale + u_rest; vec2 at = vec2(p.x, u_view.y - p.y);
  vec3 c = texelFetch(u_image, ivec2(clamp(at, vec2(0.), u_view - 1.)), 0).rgb;
  c += texture(u_bloom, at / u_view).rgb * mix(.12, .5, u_night);
  vec2 q = gl_FragCoord.xy / u_screen - .5; c *= 1. - dot(q, q) * mix(.12, .5, u_night);
  o_color = vec4(c, 1.);
  if (u_front >= 0.) {
    // From outside in: nothing, four shades of ice, the town. EDGE in renderer.ts is how wide that gets.
    vec2 v = floor(at); float crystals = noise(v * .05) * .6 + noise(v * .19) * .4;
    float past = u_front - length((v - u_view * .5) * vec2(1., 1.3)) - crystals * 60.;
    int shade = int(floor(past / 12. + bayer(ivec2(v))));
    if (shade < 1) o_color = vec4(0.);
    else if (shade < 5) o_color = vec4(texelFetch(u_palette, ivec2(FROST[shade - 1], 0), 0).rgb, 1.);
  }
}`;
