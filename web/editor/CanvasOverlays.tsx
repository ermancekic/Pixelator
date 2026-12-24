import { useMemo } from 'react';
import { autotileLayout, TEMPLATE_COLUMNS, templateRows } from '../core/tiles';
import type { PixelDocument, Tileset } from '../core/types';
import { useT } from '../i18n';
import { selectionOutline } from '../selection-helpers';
import type { Selection } from '../selection-helpers';
import { KEY_LABELS } from '../TilePanel';
import type { TemplateHint } from '../TilePanel';
import type { Point } from '../view-helpers';

/** Tiles narrower than this on screen show only the number of their key tile. */
const MIN_LABELED_TILE = 64;

/** Marks where an autotile template lies and which key tile belongs in which cell. */
export function TemplateOverlay({ tileset, hint, zoom }: { tileset: Tileset; hint: TemplateHint; zoom: number }) {
  const t = useT();
  const width = tileset.tileWidth * zoom,
    height = tileset.tileHeight * zoom;
  return (
    <div
      className="template-hint"
      style={{
        left: hint.x * width,
        top: hint.y * height,
        width: TEMPLATE_COLUMNS * width,
        height: templateRows(hint.template) * height,
      }}
      aria-hidden="true"
    >
      {autotileLayout(hint.template)
        .filter(cell => cell.key)
        .map((cell, i) => (
          <span
            key={cell.key}
            className="template-key"
            style={{ left: cell.column * width, top: cell.row * height, width, height }}
            title={t(KEY_LABELS[cell.key!])}
          >
            <b>{i + 1}</b>
            {width >= MIN_LABELED_TILE && <small>{t(KEY_LABELS[cell.key!])}</small>}
          </span>
        ))}
    </div>
  );
}

/** Outlines a rectangle, or every edge of a shaped selection. */
export function SelectionOverlay({
  selection,
  document,
  zoom,
}: {
  selection: Selection | null;
  document: PixelDocument;
  zoom: number;
}) {
  const path = useMemo(() => (selection?.mask ? selectionOutline(selection) : ''), [selection]);
  if (!selection) return null;
  const { rect, mask } = selection;
  return mask ? (
    <svg
      className="selection-mask"
      viewBox={`0 0 ${document.width} ${document.height}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <path d={path} />
    </svg>
  ) : (
    <div
      className="selection-overlay"
      style={{ left: rect.x * zoom, top: rect.y * zoom, width: rect.width * zoom, height: rect.height * zoom }}
    />
  );
}

/** The path of a lasso, or a polygon's corners with a line to the pointer. */
export function PathOverlay({
  lasso,
  corners,
  cursor,
  document,
}: {
  lasso: Point[] | null;
  corners: Point[] | null;
  cursor: Point | null;
  document: PixelDocument;
}) {
  if (!lasso && !corners) return null;
  const path = [...(lasso ?? corners ?? []), ...(corners && cursor ? [cursor] : [])];
  return (
    <svg
      className="path-overlay"
      viewBox={`0 0 ${document.width} ${document.height}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <polyline points={path.map(point => `${point.x + 0.5},${point.y + 0.5}`).join(' ')} />
      {corners?.map((point, i) => (
        <rect key={i} x={point.x + 0.25} y={point.y + 0.25} width=".5" height=".5" />
      ))}
    </svg>
  );
}
