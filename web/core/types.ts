import type { Direction, Pattern } from './paint.js';
import type { AutotileTemplate } from './tiles.js';

export type AssetType = 'character' | 'item' | 'prop' | 'ui' | 'tileset';
export type PixelStyle = '1-bit' | 'game-boy' | '8-bit' | '16-bit';
export type Perspective = 'front' | 'side' | 'top-down' | 'three-quarter' | 'isometric';
/** A named run of palette indices from dark to light, for shading one material consistently. */
export interface ColorRamp {
  name: string;
  indices: number[];
}
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface PixelLayer {
  id: string;
  name: string;
  visible: boolean;
  locked: boolean;
}
/** One frame of the animation; cels hold one raster per layer ID. */
export interface PixelFrame {
  id: string;
  durationMs: number;
  cels: Record<string, number[]>;
}
export type TagDirection = 'forward' | 'reverse' | 'pingpong';
/** A named frame range; from/to are zero-based and inclusive. */
export interface AnimationTag {
  name: string;
  from: number;
  to: number;
  direction: TagDirection;
  loop: boolean;
}
export type AnimationTagInput = Pick<AnimationTag, 'name' | 'from' | 'to'> &
  Partial<Pick<AnimationTag, 'direction' | 'loop'>>;
export type TerrainMode = 'corner' | 'edge' | 'mixed';
export interface TerrainType {
  name: string;
  color: string;
}
/**
 * Metadata of one grid tile; id counts row by row. terrain has nine slots: Tiled's Wang ID order (top, top-right, right,
 * bottom-right, bottom, bottom-left, left, top-left) plus the center; 0 is unset, n refers to terrains[n - 1].
 * collision rectangles use pixel coordinates inside the tile.
 */
export interface TileInfo {
  id: number;
  name?: string;
  type?: string;
  probability?: number;
  collision?: Rect[];
  terrain?: number[];
}
/** A tile grid over the whole canvas, one terrain set and per-tile metadata; frames animate every tile together. */
export interface Tileset {
  tileWidth: number;
  tileHeight: number;
  terrainMode: TerrainMode;
  terrains: TerrainType[];
  tiles: TileInfo[];
}
export type TileInfoInput = { id: number } & { [K in Exclude<keyof TileInfo, 'id'>]?: TileInfo[K] | null };
export interface PixelDocument {
  schemaVersion: 2;
  width: number;
  height: number;
  palette: string[];
  maxColors: number;
  paletteLocked: boolean;
  /** Role names parallel to palette ("" = unnamed; index 0 is transparency). */
  paletteNames?: string[];
  ramps?: ColorRamp[];
  layers: PixelLayer[];
  frames: PixelFrame[];
  tags: AnimationTag[];
  pivot: { x: number; y: number };
  tileset?: Tileset;
}
export interface ProjectStyle {
  preset: PixelStyle;
  palette: string[];
  maxColors: number;
  paletteLocked: boolean;
  width: number;
  height: number;
  perspective: Perspective;
  lighting: string;
  outline: string;
  theme: string;
  /** Defaults for new assets that use the project palette. */
  paletteNames?: string[];
  ramps?: ColorRamp[];
}
export interface Project {
  id: string;
  name: string;
  style: ProjectStyle;
  createdAt: string;
}
/** A project with what its overview card shows: asset count, last change and the most recently changed assets. */
export interface ProjectOverview extends Project {
  assetCount: number;
  updatedAt: string;
  previews: { id: string; name: string; headRevisionId: string }[];
}
export interface Asset {
  id: string;
  projectId: string;
  name: string;
  type: AssetType;
  tags: string[];
  headRevisionId: string;
  sourceAssetId?: string;
  style: ProjectStyle;
  createdAt: string;
  updatedAt: string;
}
export interface Issue {
  code: string;
  severity: 'error' | 'warning';
  message: string;
  layerId?: string;
  frameId?: string;
}
export interface FrameReport {
  frameId: string;
  opaquePixels: number;
  boundingBox: Rect | null;
}
export interface ValidationReport {
  valid: boolean;
  issues: Issue[];
  colorCount: number;
  opaquePixels: number;
  boundingBox: Rect | null;
  isolatedPixels: number;
  /** Non-isolated pixels with no matching color within two pixels or one dither tile along either axis. */
  strayPixels: number;
  frames?: FrameReport[];
}
/** changedPixels counts changed (frame, position) pairs; boundingBox covers all frames. */
export interface PixelDiff {
  changedPixels: number;
  changedLayers: string[];
  changedFrames: string[];
  boundingBox: Rect | null;
}
export interface Revision {
  id: string;
  assetId: string;
  parentId: string | null;
  document: PixelDocument;
  label: string;
  actor: 'human' | 'agent' | 'import';
  runId?: string;
  operations: Operation[];
  validation: ValidationReport;
  createdAt: string;
}
export type RevisionSummary = Pick<Revision, 'id' | 'assetId' | 'parentId' | 'label' | 'actor' | 'createdAt'>;
export interface AssetDetail {
  asset: Asset;
  revision: Revision;
}
/** An asset made from a file, with notes about what the file held that an asset cannot. */
export interface ImportedAsset extends AssetDetail {
  notes?: string[];
}
export interface EditScope {
  layerIds: string[];
  rect?: Rect;
  /** Writable pixels inside rect, one string per row: "#" writable, "." protected. */
  mask?: string[];
  /** Writable frames; omitted means every frame. */
  frameIds?: string[];
  allowPaletteChanges?: boolean;
  allowLayerChanges?: boolean;
  allowFrameChanges?: boolean;
}
/**
 * frameIds repeats a drawing operation on several frames; "all" means every frame the edit scope allows. clip drops opaque
 * pixels beyond the canvas instead of failing.
 */
type DrawingBase = { layerId: string; frameId?: string; frameIds?: string[] | 'all'; clip?: boolean };
/** A dither pattern for a shape or fill: the color where it applies, secondary (or nothing) in its gaps. */
type Patterned = { pattern?: Pattern; secondary?: number };
/** An operation that writes pixels on one layer, in one or several frames. */
export type DrawingOperation =
  | (DrawingBase & { op: 'pixels'; points: [number, number, number][] })
  | (DrawingBase & { op: 'patch'; x: number; y: number; width: number; height: number; pixels: number[] })
  | (DrawingBase & {
      op: 'rows';
      x: number;
      y: number;
      rows: string[];
      mode?: 'replace' | 'over';
      encoding?: 'char' | 'hex';
    })
  | (DrawingBase & { op: 'line'; x1: number; y1: number; x2: number; y2: number; color: number })
  | (DrawingBase &
      Patterned & {
        op: 'rect' | 'ellipse';
        x: number;
        y: number;
        width: number;
        height: number;
        color: number;
        filled?: boolean;
      })
  | (DrawingBase & Patterned & { op: 'polygon'; points: [number, number][]; color: number; filled?: boolean })
  | (DrawingBase & { op: 'curve'; points: [number, number][]; color: number })
  | (DrawingBase &
      Patterned & {
        op: 'fill';
        x: number;
        y: number;
        color: number;
        reference?: 'layer' | 'composite';
        contiguous?: boolean;
      })
  | (DrawingBase & {
      op: 'gradient';
      x: number;
      y: number;
      width: number;
      height: number;
      colors: number[];
      direction?: Direction;
      dither?: boolean;
      preserveTransparency?: boolean;
    })
  | (DrawingBase & { op: 'move' | 'copy'; dx: number; dy: number; rect?: Rect })
  | (DrawingBase & { op: 'flip'; axis: 'x' | 'y'; rect?: Rect })
  | (DrawingBase & { op: 'mirror'; from: 'left' | 'right' | 'top' | 'bottom'; rect?: Rect })
  | (DrawingBase & { op: 'rotate'; turns: 1 | 2 | 3; rect?: Rect })
  | (DrawingBase & { op: 'rotate_free'; degrees: number; pivot?: [number, number]; rect?: Rect })
  | (DrawingBase & { op: 'replace'; from: number; to: number; rect?: Rect })
  | (DrawingBase & {
      op: 'outline';
      color?: number;
      rect?: Rect;
      reference?: 'layer' | 'composite';
      corners?: boolean;
      darken?: number;
    })
  | (DrawingBase & { op: 'shift'; dx: number; dy: number; rect?: Rect })
  | (DrawingBase & { op: 'autotile'; template: AutotileTemplate; x?: number; y?: number; terrain?: number })
  | (DrawingBase & {
      op: 'stamp';
      sourceAssetId?: string;
      sourceLayerId?: string;
      sourceFrameId?: string;
      rect?: Rect;
      dx?: number;
      dy?: number;
      mode?: 'over' | 'replace';
      colorMatch?: 'exact' | 'nearest';
    });
/** Drawing operations whose cells follow from their geometry alone. */
export type ShapeOperation = Extract<DrawingOperation, { op: 'line' | 'rect' | 'ellipse' | 'polygon' }>;
/** Everything the service applies. The editor's engine draws and replays only some of it, see engine.ts. */
export type Operation =
  | DrawingOperation
  | { op: 'add_frame'; id: string; index?: number; durationMs?: number }
  | { op: 'duplicate_frame'; frameId: string; id: string; index?: number }
  | { op: 'remove_frame'; frameId: string }
  | { op: 'reorder_frames'; frameIds: string[] }
  | { op: 'frame_duration'; frameIds: string[]; durationMs: number }
  | { op: 'set_tags'; tags: AnimationTagInput[] }
  | { op: 'add_layer'; id: string; name: string }
  | { op: 'duplicate_layer'; layerId: string; id: string; name: string }
  | { op: 'remove_layer'; layerId: string }
  | { op: 'update_layer'; layerId: string; name?: string; visible?: boolean; locked?: boolean }
  | { op: 'reorder_layers'; layerIds: string[] }
  | { op: 'merge_layers'; layerIds: string[] }
  | { op: 'resize_canvas'; width: number; height: number; offsetX?: number; offsetY?: number }
  | {
      op: 'palette';
      colors: string[];
      remap?: 'index' | 'nearest';
      maxColors?: number;
      names?: (string | null)[];
      ramps?: ColorRamp[];
    }
  | { op: 'palette_names'; names?: { index: number; name: string | null }[]; ramps?: ColorRamp[] }
  | { op: 'pivot'; x: number; y: number }
  | { op: 'tileset'; tileWidth?: number; tileHeight?: number; terrainMode?: TerrainMode; terrains?: TerrainType[] }
  | { op: 'remove_tileset' }
  | {
      op: 'pose';
      sourceFrameId: string;
      parts: { layerId: string; joint: [number, number]; parent?: string }[];
      poses: {
        frameId: string;
        moves?: { layerId: string; degrees?: number; dx?: number; dy?: number }[];
        ground?: number;
      }[];
    }
  | { op: 'tile_properties'; tiles: TileInfoInput[] };
export interface ApplyResult {
  asset: Asset;
  revision: Revision;
  diff: PixelDiff;
}
export type McpAgent = 'claude' | 'codex' | 'antigravity';
export interface McpAgentStatus {
  connected: boolean;
  sessions: number;
  lastSeenAt: string | null;
}
export interface McpStatus {
  running: boolean;
  endpoint: string;
  startedAt: string | null;
  requests: number;
  toolCalls: number;
  activeRequests: number;
  lastRequestAt: string | null;
  agents: Record<McpAgent, McpAgentStatus>;
}
