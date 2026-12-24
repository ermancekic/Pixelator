import { useEffect, useRef } from 'react';
import type { CSSProperties, ReactNode } from 'react';
import { paint, paintOnion } from '../AssetPreview';
import type { AssetSession } from '../hooks/useAssetSession';
import type { View } from '../hooks/useCanvasView';
import type { Drawing } from '../hooks/useDrawing';
import type { Frames } from '../hooks/useFrames';
import type { Tools } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { ReferenceOverlay } from '../ReferenceImage';
import type { ReferenceImage } from '../ReferenceImage';
import type { TemplateHint } from '../TilePanel';
import { toolLabel } from '../tools';
import { panTransform } from '../view-helpers';
import { PathOverlay, SelectionOverlay, TemplateOverlay } from './CanvasOverlays';

/** The copies around the canvas in seamless mode, as steps of a whole canvas. */
const GHOSTS: [number, number][] = [
  [-1, -1],
  [0, -1],
  [1, -1],
  [-1, 0],
  [1, 0],
  [-1, 1],
  [0, 1],
  [1, 1],
];
/** Below this zoom the pixel grid would hide the pixels. */
const MIN_GRID_ZOOM = 4;

/** The canvas on its stage with everything drawn over it. `children` stand in while no asset is open. */
export function CanvasStage({
  session: { document, detail },
  frames: { frameId, onion, onionVisible },
  tools: { tool, wrap, seamless },
  view,
  drawing,
  reference,
  hint,
  grid,
  tileGrid,
  loading,
  children,
}: {
  session: AssetSession;
  frames: Frames;
  tools: Tools;
  view: View;
  drawing: Drawing;
  reference: ReferenceImage | null;
  hint: TemplateHint | null;
  grid: boolean;
  tileGrid: boolean;
  loading: boolean;
  children: ReactNode;
}) {
  const t = useT();
  const { zoom } = view;
  const onionCanvas = useRef<HTMLCanvasElement>(null);
  const ghosts = useRef<(HTMLCanvasElement | null)[]>([]);
  useEffect(() => {
    if (document && drawing.canvas.current) paint(drawing.canvas.current, document, { frameId });
  }, [document, frameId]);
  useEffect(() => {
    if (document && seamless !== 'off')
      for (const ghost of ghosts.current) if (ghost) paint(ghost, document, { frameId });
  }, [document, frameId, seamless]);
  useEffect(() => {
    if (document && onionCanvas.current && onionVisible) paintOnion(onionCanvas.current, document, frameId, onion);
  }, [document, frameId, onionVisible, onion.before, onion.after]);
  const tileset = document?.tileset;
  return (
    <div
      ref={view.stage}
      className={`canvas-stage tool-${tool}${view.panReady ? ' pan-ready' : ''}${view.panning ? ' is-panning' : ''}`}
      tabIndex={0}
      role="region"
      aria-label={t('Zeichenfläche')}
      {...view.pan}
      onAuxClick={event => {
        if (event.button === 1) event.preventDefault();
      }}
    >
      {document ? (
        <div
          ref={view.artboard}
          className={`canvas-artboard checker${grid && zoom >= MIN_GRID_ZOOM ? ' show-grid' : ''}`}
          style={
            {
              width: document.width * zoom,
              height: document.height * zoom,
              transform: panTransform(view.offset),
              '--pixel-size': `${zoom}px`,
            } as CSSProperties
          }
        >
          <ReferenceOverlay reference={reference} />
          {seamless !== 'off' &&
            GHOSTS.map(([dx, dy], i) =>
              (dx === 0 || wrap.x) && (dy === 0 || wrap.y) ? (
                <canvas
                  key={`${dx}:${dy}`}
                  ref={element => {
                    ghosts.current[i] = element;
                  }}
                  className="ghost-canvas"
                  style={{ left: `${dx * 100}%`, top: `${dy * 100}%` }}
                  aria-hidden="true"
                  {...drawing.pointer}
                />
              ) : null,
            )}
          {onionVisible && <canvas ref={onionCanvas} className="onion-canvas" aria-hidden="true" />}
          <canvas
            ref={drawing.canvas}
            {...drawing.pointer}
            onLostPointerCapture={drawing.lost}
            onPointerLeave={drawing.leave}
            aria-label={t('{name}, {width} mal {height} Pixel. {tool} aktiv.', {
              name: detail?.asset.name ?? 'Asset',
              width: document.width,
              height: document.height,
              tool: t(toolLabel(tool)),
            })}
          />
          {tileset && tileGrid && (
            <div
              className="tile-grid-overlay"
              style={{ backgroundSize: `${tileset.tileWidth * zoom}px ${tileset.tileHeight * zoom}px` }}
              aria-hidden="true"
            />
          )}
          {tileset && hint && <TemplateOverlay tileset={tileset} hint={hint} zoom={zoom} />}
          <SelectionOverlay selection={drawing.selection} document={document} zoom={zoom} />
          <PathOverlay lasso={drawing.lasso} corners={drawing.corners} cursor={drawing.cursor} document={document} />
        </div>
      ) : (
        children
      )}
      {loading && (
        <div className="loading-overlay" role="status">
          <span className="spinner" /> {t('Laden …')}
        </div>
      )}
    </div>
  );
}
