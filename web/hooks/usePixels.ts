import { useState } from 'react';
import { getFrame } from '../core/engine';
import type { EditScope, Operation } from '../core/types';
import { replaceOperations } from '../drawing-helpers';
import { t } from '../i18n';
import { selectionContains, selectionScope, transformSelection, unionRect } from '../selection-helpers';
import type { Selection } from '../selection-helpers';
import { drawingScope, pixelsOperation } from '../stroke';
import type { AssetSession } from './useAssetSession';
import type { Drawing } from './useDrawing';
import type { Messages } from './useMessages';
import type { Reference } from './useToolOptions';

export type Pixels = ReturnType<typeof usePixels>;

/** Commands that change the pixels of the selection, or of the whole active layer without one. */
export function usePixels(
  { document, detail, layerId, activeLayer, editable, canDraw, apply }: AssetSession,
  { selection, setSelection }: Pick<Drawing, 'selection' | 'setSelection'>,
  frameId: string,
  color: number,
  { flash, setError }: Messages,
) {
  const [outline, setOutline] = useState({ corners: true, reference: 'layer' as Reference });
  const [replacement, setReplacement] = useState({ color: 1, allLayers: false, allFrames: false });
  const cel = { layerId, frameId };
  const inRect = selection ? { rect: selection.rect } : {};
  const rectScope: EditScope = { layerIds: [layerId], frameIds: [frameId], ...inRect };

  const clear = async (area: Selection, label: string) => {
    if (!detail || !canDraw) return;
    const base = detail.revision.document;
    const raster = getFrame(base, frameId).cels[layerId];
    const points: [number, number, number][] = [];
    const { rect } = area;
    for (let y = rect.y; y < rect.y + rect.height; y++)
      for (let x = rect.x; x < rect.x + rect.width; x++)
        if (raster[y * base.width + x] && selectionContains(area, x, y)) points.push([x, y, 0]);
    return apply(pixelsOperation(layerId, frameId, points), label, drawingScope({ ...cel, selection: area }));
  };
  const transform = async (
    change: { op: 'flip'; axis: 'x' | 'y' } | { op: 'rotate'; turns: 1 },
    label: string,
  ): Promise<void> => {
    if (!canDraw || !detail) return;
    // Shaped selections, and rotations that swap a selection's width and height, are lifted and dropped in the editor.
    if (!selection || (!selection.mask && change.op === 'flip')) {
      await apply([{ ...change, ...cel, ...inRect }], label, rectScope);
      return;
    }
    const base = detail.revision.document;
    try {
      const result = transformSelection(
        getFrame(base, frameId).cels[layerId],
        base.width,
        base.height,
        selection,
        change.op === 'flip' ? { axis: change.axis } : { turns: 1 },
      );
      const rect = unionRect(selection.rect, result.selection.rect);
      const saved = await apply(pixelsOperation(layerId, frameId, result.points), label, { ...rectScope, rect });
      if (saved) setSelection(result.selection);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return {
    clear,
    clearSelection: () => {
      if (selection) void clear(selection, t('Auswahl gelöscht'));
    },
    flip: (axis: 'x' | 'y') =>
      void transform({ op: 'flip', axis }, axis === 'x' ? t('Horizontal gespiegelt') : t('Vertikal gespiegelt')),
    rotate: () => void transform({ op: 'rotate', turns: 1 }, t('90° gedreht')),
    /** A lasso or wand selection; the engine shifts rectangles only. */
    shapedSelection: !!selection?.mask,
    canShift: canDraw && !selection?.mask,
    shiftHalf: () => {
      if (!canDraw || !document) return;
      const { width, height } = selection?.rect ?? document;
      const shift: Operation = {
        op: 'shift',
        ...cel,
        dx: Math.floor(width / 2),
        dy: Math.floor(height / 2),
        ...inRect,
      };
      void apply([shift], t('Um halbe Größe versetzt'), rectScope);
    },
    outline,
    setOutline,
    canOutline: canDraw && !!color,
    drawOutline: () => {
      if (!canDraw || !color) return;
      const scope = drawingScope({ ...cel, selection });
      void apply([{ op: 'outline', ...cel, color, ...outline, ...inRect }], t('Kontur gezeichnet'), scope);
    },
    replacement,
    setReplacement,
    replaceColor: () => {
      if (!detail || !editable || !activeLayer) return;
      const base = detail.revision.document;
      const { allLayers, allFrames } = replacement;
      const target = Math.min(replacement.color, base.palette.length - 1);
      const layers = (allLayers ? base.layers : [activeLayer]).filter(layer => !layer.locked);
      const frames = allFrames ? base.frames : base.frames.filter(frame => frame.id === frameId);
      const operations = replaceOperations(base, layers, frames, color, target, selection);
      if (!operations.length) {
        flash(
          layers.length
            ? t('Die aktive Farbe kommt im gewählten Bereich nicht vor.')
            : t('Alle gewählten Ebenen sind gesperrt.'),
        );
        return;
      }
      void apply(operations, t('Farbe ersetzt'), {
        layerIds: layers.map(layer => layer.id),
        ...(allFrames ? {} : { frameIds: [frameId] }),
        ...(selection ? selectionScope(selection) : {}),
      });
    },
  };
}
