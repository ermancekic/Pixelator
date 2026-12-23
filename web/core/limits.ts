// The limits the engine checks and the editor applies to its own inputs; crates/engine has the same numbers.
export { MAX_COLORS } from './raster-text.js';
export { MAX_TERRAINS, MAX_TILE_TEXT, TEMPLATE_COLUMNS } from './tiles.js';

/** The largest canvas, 4096×4096 pixels in any shape. */
export const MAX_CANVAS_PIXELS = 4096 * 4096;
export const MAX_LAYERS = 32;
export const MAX_FRAMES = 64;
export const MAX_TAGS = 32;
export const DEFAULT_FRAME_MS = 100;
export const MIN_FRAME_MS = 10;
export const MAX_FRAME_MS = 60000;
/** Characters in the name of a layer, tag or terrain. */
export const MAX_NAME = 160;
export const MAX_COLOR_NAME = 40;
export const MAX_RAMPS = 16;
export const MAX_POLYGON_POINTS = 128;
export const MAX_TILE_PROBABILITY = 1000;
/** Collision rectangles of one tile. */
export const MAX_COLLISIONS = 8;
