import { useEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import { getFrame, previewOperations, readIndices } from '../core/engine';
import { MAX_POLYGON_POINTS } from '../core/limits';
import { tileAt, tileGrid, tileRect } from '../core/tiles';
import type { PixelDocument } from '../core/types';
import { t } from '../i18n';
import {
  combineSelections,
  polygonSelection,
  rectSelection,
  selectionContains,
  wandSelection,
} from '../selection-helpers';
import type { Selection, SelectionMode } from '../selection-helpers';
import { drawingScope, extendPath, patternFields, polygonOperations, rectBetween, strokeResult } from '../stroke';
import type { DrawContext, Stroke } from '../stroke';
import { toolLabel, WRAP_TOOLS } from '../tools';
import { canvasPoint, createFrameQueue } from '../view-helpers';
import type { Point } from '../view-helpers';
import type { AssetSession, DocumentListener } from './useAssetSession';
import type { View } from './useCanvasView';
import type { Frames } from './useFrames';
import type { Messages } from './useMessages';
import type { Tools } from './useToolOptions';

const samePoint = (a: Point | null | undefined, b: Point) => a?.x === b.x && a.y === b.y;

export type Drawing = ReturnType<typeof useDrawing>;

/** What the pointer draws and marks on the canvas: strokes, polygons, the selection and the chosen tile. */
export function useDrawing(
  session: AssetSession,
  { frameId, stop: stopPlayback }: Frames,
  tools: Tools,
  view: Pick<View, 'stage' | 'panReady' | 'isPanning'>,
  { flash, setError }: Messages,
) {
  const { document, detail, layerId, setPreview, apply } = session;
  const { tool, wrap } = tools;
  const canvas = useRef<HTMLCanvasElement>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [lasso, setLasso] = useState<Point[] | null>(null);
  const [corners, setCorners] = useState<Point[] | null>(null);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [tile, setTile] = useState<number | null>(null);
  const stroke = useRef<Stroke | null>(null);
  const polygon = useRef<(DrawContext & { corners: Point[] }) | null>(null);
  const [previews] = useState(createFrameQueue<Point>);

  /** Drops an unfinished stroke or polygon. */
  const cancel = () => {
    previews.cancel();
    const draw = stroke.current;
    stroke.current = null;
    if (draw) {
      setPreview(null);
      if (draw.tool === 'selection' || draw.tool === 'lasso') {
        setSelection(draw.selection);
        setLasso(null);
      }
      if (canvas.current?.hasPointerCapture(draw.pointerId)) canvas.current.releasePointerCapture(draw.pointerId);
    }
    if (polygon.current) {
      polygon.current = null;
      setCorners(null);
      setPreview(null);
    }
  };
  useEffect(() => {
    if (tool !== 'polygon' && polygon.current) cancel();
  }, [tool]);

  const tileset = document?.tileset;
  useEffect(() => {
    if (tile !== null && (!tileset || tile >= tileGrid(tileset, document!.width, document!.height).count))
      setTile(null);
  }, [tileset, document?.width, document?.height, tile]);

  const documentChanged: DocumentListener = change => {
    if (change === 'renamed') return;
    if (change !== 'viewed') cancel();
    if (change !== 'saved') setSelection(null);
    if (change === 'opening' || change === 'closed') setTile(null);
    if (change === 'closed') setCursor(null);
  };

  const position = (event: { clientX: number; clientY: number }): Point =>
    canvasPoint(
      { x: event.clientX, y: event.clientY },
      canvas.current!.getBoundingClientRect(),
      document!,
      wrap,
      WRAP_TOOLS.includes(tool),
    );
  const select = (base: PixelDocument, current: Selection | null, next: Selection | null, mode: SelectionMode) =>
    setSelection(combineSelections(current, next, mode, base.width, base.height));

  /** Shows the stroke as it would be drawn if it ended here. */
  const previewStroke = (end: Point) => {
    const current = stroke.current;
    if (!current) return;
    if (current.tool === 'selection') {
      current.last = end;
      select(current.base, current.selection, rectSelection(rectBetween(current.start, end)), current.selectMode);
      return;
    }
    if (current.tool === 'lasso') {
      current.last = end;
      if (!samePoint(current.points.at(-1), end)) current.points.push(end);
      setLasso([...current.points]);
      return;
    }
    current.operations = [];
    try {
      extendPath(current, end);
      const result = strokeResult(current, end);
      current.last = result.end;
      setPreview(result.operations.length ? previewOperations(current.base, result.operations, result.scope) : null);
      current.operations = result.operations;
      current.scope = result.scope;
    } catch (e) {
      current.last = end;
      setPreview(null);
      flash((e as Error).message);
    }
  };
  const previewPolygon = (pointer: Point) => {
    const draft = polygon.current;
    if (!draft) return;
    try {
      const operations = polygonOperations(draft, [...draft.corners, pointer]);
      setPreview(operations.length ? previewOperations(draft.base, operations, drawingScope(draft)) : null);
    } catch (e) {
      setPreview(null);
      flash((e as Error).message);
    }
  };
  const commitPolygon = () => {
    const draft = polygon.current;
    if (!draft) return;
    previews.cancel();
    polygon.current = null;
    setCorners(null);
    try {
      const operations = polygonOperations(draft, draft.corners);
      if (operations.length) void apply(operations, 'Polygon', drawingScope(draft));
      else setPreview(null);
    } catch (e) {
      setPreview(null);
      setError((e as Error).message);
    }
  };
  const addCorner = (context: DrawContext, p: Point) => {
    const draft = polygon.current;
    if (!draft) {
      polygon.current = { ...context, corners: [p] };
      setCorners([p]);
      previewPolygon(p);
      return;
    }
    if (draft.corners.length >= 3 && samePoint(draft.corners[0], p)) {
      commitPolygon();
      return;
    }
    if (samePoint(draft.corners.at(-1), p)) return;
    if (draft.corners.length >= MAX_POLYGON_POINTS) {
      flash(t('Ein Polygon hat höchstens 128 Ecken. Enter schließt es.'));
      return;
    }
    draft.corners.push(p);
    setCorners([...draft.corners]);
    previewPolygon(p);
  };
  const fillAt = (context: DrawContext, { x, y }: Point) => {
    if (selection && !selectionContains(selection, x, y)) return;
    const { color, reference, contiguous } = tools;
    void apply(
      [{ op: 'fill', layerId, frameId, x, y, color, reference, contiguous, ...patternFields(context) }],
      context.pattern === 'solid' ? t('Fläche gefüllt') : t('Fläche mit Muster gefüllt'),
      drawingScope(context),
    );
  };
  const selectTile = (id: number) => {
    const current = detail?.revision.document;
    if (!current?.tileset) return;
    setTile(id);
    setSelection(rectSelection(tileRect(current.tileset, current.width, id)));
  };

  const pointerDown = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!document || !detail || !session.editable || event.button !== 0 || !event.isPrimary) return;
    if (view.panReady || view.isPanning() || stroke.current) return;
    event.preventDefault();
    view.stage.current?.focus({ preventScroll: true });
    stopPlayback();
    const p = position(event);
    setCursor(p);
    const base = detail.revision.document;
    const mode: SelectionMode = event.shiftKey ? 'add' : event.altKey ? 'subtract' : 'replace';
    if (tool === 'eyedropper') {
      const color = readIndices(document, undefined, frameId)[p.y * document.width + p.x];
      tools.set(event.altKey ? { secondary: color } : { color });
      return;
    }
    if (tool === 'tile') {
      if (base.tileset) selectTile(tileAt(base.tileset, base.width, p.x, p.y));
      else flash(t('Dieses Asset hat kein Kachelraster. Lege es im Bereich Kacheln an.'));
      return;
    }
    if (tool === 'wand') {
      const composite = tools.reference === 'composite';
      const indices = composite ? readIndices(base, undefined, frameId) : getFrame(base, frameId).cels[layerId];
      if (!indices) return;
      select(base, selection, wandSelection(indices, base.width, base.height, p.x, p.y, tools.contiguous), mode);
      return;
    }
    const selecting = tool === 'selection' || tool === 'lasso';
    if (!selecting && !session.canDraw) {
      flash(t('Wähle eine sichtbare, entsperrte Ebene.'));
      return;
    }
    const context = tools.drawContext({ base, layerId, frameId }, selection);
    if (tool === 'fill') {
      fillAt(context, p);
      return;
    }
    if (tool === 'polygon') {
      addCorner(context, p);
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    stroke.current = {
      ...context,
      pointerId: event.pointerId,
      tool,
      start: p,
      last: p,
      points: tool === 'lasso' ? [p] : [],
      operations: [],
      scope: drawingScope(context),
      copy: tool === 'move' && (tools.copy || event.altKey),
      selectMode: mode,
    };
    previewStroke(p);
  };
  const pointerMove = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!document || view.isPanning()) return;
    const p = position(event);
    setCursor(previous => (samePoint(previous, p) ? previous : p));
    if (polygon.current) {
      previews.push(p, previewPolygon);
      return;
    }
    const current = stroke.current;
    if (current?.pointerId !== event.pointerId || samePoint(previews.waiting() ?? current.last, p)) return;
    // The path takes every pointer position; only its preview waits for the next frame.
    if (current.tool === 'lasso') {
      if (!samePoint(current.points.at(-1), p)) current.points.push(p);
    } else extendPath(current, p);
    previews.push(p, previewStroke);
  };
  const pointerUp = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    const current = stroke.current;
    if (current?.pointerId !== event.pointerId) return;
    previews.cancel();
    previewStroke(position(event));
    stroke.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId))
      event.currentTarget.releasePointerCapture(event.pointerId);
    const { base, start, last, points, operations } = current;
    if (current.tool === 'selection') return;
    if (current.tool === 'lasso') {
      setLasso(null);
      const area = points.length >= 3 ? polygonSelection(points, base.width, base.height) : null;
      select(base, current.selection, area, current.selectMode);
      return;
    }
    if (!operations.length) {
      setPreview(null);
      return;
    }
    if (current.tool === 'move' && current.selection) {
      const { rect, mask } = current.selection;
      setSelection({ rect: { ...rect, x: rect.x + last.x - start.x, y: rect.y + last.y - start.y }, mask });
    }
    void apply(operations, current.copy ? t('Auswahl kopiert') : t(toolLabel(current.tool)), current.scope);
  };
  const lost = (event: ReactPointerEvent<HTMLCanvasElement>) => {
    if (stroke.current?.pointerId === event.pointerId) cancel();
  };

  return {
    canvas,
    selection,
    setSelection,
    selectAll: () => {
      if (document) setSelection(rectSelection({ x: 0, y: 0, width: document.width, height: document.height }));
    },
    /** The path of a lasso in progress. */
    lasso,
    /** The corners of a polygon in progress. */
    corners,
    cursor,
    tile,
    selectTile,
    commitPolygon,
    cancel,
    stroking: () => !!stroke.current,
    drawingPolygon: () => !!polygon.current,
    leave: () => {
      if (!stroke.current) setCursor(null);
    },
    /** Pointer handlers of the canvas and of the copies around it in seamless mode. */
    pointer: {
      onPointerDown: pointerDown,
      onPointerMove: pointerMove,
      onPointerUp: pointerUp,
      onDoubleClick: commitPolygon,
      onPointerCancel: lost,
    },
    lost,
    documentChanged,
  };
}
