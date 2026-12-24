import { useState } from 'react';
import type { Pattern } from '../core/paint';
import type { PixelDocument } from '../core/types';
import { brushOffsets, NO_WRAP, shadeRamp } from '../drawing-helpers';
import type { BrushShape, ShadeRamp } from '../drawing-helpers';
import type { Selection } from '../selection-helpers';
import type { DrawContext } from '../stroke';
import { MAX_BRUSH, PATTERN_TOOLS, WRAP_TOOLS } from '../tools';
import type { Tool } from '../view-helpers';
import type { DocumentListener } from './useAssetSession';

export type WrapMode = 'off' | 'x' | 'y' | 'both';
export type Reference = 'layer' | 'composite';
export interface ToolOptions {
  tool: Tool;
  /** Palette indices; a smaller palette shows its last color instead. */
  color: number;
  secondary: number;
  brushSize: number;
  brushShape: BrushShape;
  pattern: Pattern;
  /** Whether the gaps of a pattern take the secondary color. */
  patternSecondary: boolean;
  shadeDirection: 1 | -1;
  shadeOrder: ShadeRamp;
  mirrorX: boolean;
  mirrorY: boolean;
  pixelPerfect: boolean;
  filled: boolean;
  /** Whether the move tool leaves the original in place. */
  copy: boolean;
  /** What fill and wand look at, and whether they stop at other colors. */
  reference: Reference;
  contiguous: boolean;
  seamless: WrapMode;
}
const DEFAULTS: ToolOptions = {
  tool: 'pencil',
  color: 1,
  secondary: 0,
  brushSize: 1,
  brushShape: 'square',
  pattern: 'solid',
  patternSecondary: false,
  shadeDirection: 1,
  shadeOrder: 'palette',
  mirrorX: false,
  mirrorY: false,
  pixelPerfect: false,
  filled: false,
  copy: false,
  reference: 'layer',
  contiguous: true,
  seamless: 'off',
};

export type Tools = ReturnType<typeof useToolOptions>;

/** The chosen tool, the color pair and the options of the tool bar. */
export function useToolOptions(document: PixelDocument | undefined) {
  const [options, setOptions] = useState(DEFAULTS);
  const set = (changes: Partial<ToolOptions>) => setOptions(current => ({ ...current, ...changes }));
  const lastColor = (document?.palette.length ?? 2) - 1;
  const color = Math.min(options.color, lastColor);
  const secondary = Math.min(options.secondary, lastColor);
  const { tool, seamless } = options;
  const wrap = { x: seamless === 'x' || seamless === 'both', y: seamless === 'y' || seamless === 'both' };

  const documentChanged: DocumentListener = (_change, next) => {
    if (next) setOptions(current => ({ ...current, color: Math.min(current.color, next.palette.length - 1) }));
  };
  /** The options a stroke that starts now keeps until it ends. */
  const drawContext = (
    target: Pick<DrawContext, 'base' | 'layerId' | 'frameId'>,
    selection: Selection | null,
  ): DrawContext => {
    const pattern = PATTERN_TOOLS.includes(tool) ? options.pattern : 'solid';
    return {
      ...target,
      selection,
      color,
      secondary: pattern !== 'solid' && options.patternSecondary ? secondary : null,
      filled: options.filled,
      mirrorX: options.mirrorX,
      mirrorY: options.mirrorY,
      pixelPerfect: options.pixelPerfect,
      brush: brushOffsets(options.brushSize, options.brushShape),
      pattern,
      shade: { ramp: shadeRamp(target.base.palette, options.shadeOrder), direction: options.shadeDirection },
      wrap: WRAP_TOOLS.includes(tool) ? wrap : NO_WRAP,
    };
  };
  return {
    ...options,
    color,
    secondary,
    wrap,
    set,
    swapColors: () => set({ color: secondary, secondary: color }),
    resizeBrush: (step: 1 | -1) =>
      setOptions(current => ({
        ...current,
        brushSize: Math.max(1, Math.min(MAX_BRUSH, current.brushSize + step)),
      })),
    drawContext,
    documentChanged,
  };
}
