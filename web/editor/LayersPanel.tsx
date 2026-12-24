import { Miniature } from '../AssetPreview';
import type { PixelDocument } from '../core/types';
import type { AssetSession } from '../hooks/useAssetSession';
import type { Layers } from '../hooks/useLayers';
import type { Pixels } from '../hooks/usePixels';
import type { Reference } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { IconButton } from '../icons';

/** The layers from top to bottom and what can be done with the active one. */
export function LayersPanel({
  session,
  layers,
  pixels,
  frameId,
  color,
}: {
  session: AssetSession;
  layers: Layers;
  pixels: Pixels;
  frameId: string;
  color: number;
}) {
  const t = useT();
  const { document, layerId, setLayerId, activeLayer, editable, canDraw } = session;
  if (!document) return <div className="row-list" />;
  return (
    <>
      <div className="row-list">
        {document.layers.toReversed().map(layer => (
          <div key={layer.id} className={`list-row${layer.id === layerId ? ' selected' : ''}`}>
            <IconButton
              icon={layer.visible ? 'eye' : 'hidden'}
              label={
                layer.visible
                  ? t('{name} ausblenden', { name: layer.name })
                  : t('{name} einblenden', { name: layer.name })
              }
              disabled={!editable}
              onClick={() => layers.toggleVisible(layer)}
            />
            <button
              className="row-select"
              onClick={() => setLayerId(layer.id)}
              aria-label={t('Ebene {name} wählen', { name: layer.name })}
            >
              <span className="row-thumb checker">
                <Miniature doc={document} layerId={layer.id} frameId={frameId} />
              </span>
              <span>{layer.name}</span>
            </button>
            <IconButton
              icon={layer.locked ? 'lock' : 'unlock'}
              label={
                layer.locked ? t('{name} entsperren', { name: layer.name }) : t('{name} sperren', { name: layer.name })
              }
              disabled={!editable}
              onClick={() => layers.toggleLocked(layer)}
            />
          </div>
        ))}
      </div>
      {activeLayer && (
        <div className="row-properties">
          <input
            key={`${activeLayer.id}-${activeLayer.name}`}
            aria-label={t('Ebenenname')}
            defaultValue={activeLayer.name}
            disabled={!editable}
            onBlur={e => layers.rename(e.target.value)}
          />
          <div>
            <IconButton
              icon="arrow"
              label={t('Ebene nach oben')}
              disabled={!editable || document.layers.at(-1)?.id === layerId}
              onClick={() => layers.move(1)}
            />
            <IconButton
              icon="arrow"
              className="rotate-icon"
              label={t('Ebene nach unten')}
              disabled={!editable || document.layers[0]?.id === layerId}
              onClick={() => layers.move(-1)}
            />
            <span />
            <IconButton
              icon="copy"
              label={t('Ebene duplizieren')}
              disabled={!layers.canDuplicate}
              onClick={() => void layers.duplicate()}
            />
            <IconButton
              icon="merge"
              label={t('Mit Ebene darunter zusammenführen')}
              disabled={!layers.canMergeDown}
              onClick={() => void layers.mergeDown()}
            />
            <IconButton
              icon="flatten"
              label={t('Sichtbare Ebenen zusammenführen')}
              disabled={!layers.canFlatten}
              onClick={() => void layers.flatten()}
            />
            <IconButton icon="trash" label={t('Ebene löschen')} disabled={!layers.canRemove} onClick={layers.remove} />
          </div>
        </div>
      )}
      <div className="button-row">
        <button disabled={!canDraw} onClick={() => pixels.flip('x')} title={t('Horizontal spiegeln')}>
          {t('↔ Spiegeln')}
        </button>
        <button disabled={!canDraw} onClick={() => pixels.flip('y')} title={t('Vertikal spiegeln')}>
          ↕
        </button>
        <button disabled={!canDraw} onClick={pixels.rotate} title={t('90 Grad drehen')}>
          ↻ 90°
        </button>
        <button
          disabled={!pixels.canShift}
          onClick={pixels.shiftHalf}
          title={
            pixels.shapedSelection
              ? t('Nur für Rechteck- und Kachelauswahl')
              : t('Inhalt um die halbe Breite und Höhe versetzen, mit Umlauf; zeigt Kachelnähte in der Mitte')
          }
        >
          ⇲ ½
        </button>
      </div>
      <ColorTools document={document} pixels={pixels} color={color} canReplace={editable && !!activeLayer} />
    </>
  );
}

/** Outline and color replacement, which both work with the active color. */
function ColorTools({
  document,
  pixels,
  color,
  canReplace,
}: {
  document: PixelDocument;
  pixels: Pixels;
  color: number;
  canReplace: boolean;
}) {
  const t = useT();
  const { outline, setOutline, replacement, setReplacement } = pixels;
  return (
    <details className="compact-details layer-tools">
      <summary>{t('Kontur und Farbe ersetzen')}</summary>
      <div className="inline-form">
        <select
          aria-label={t('Konturnachbarn')}
          value={outline.corners ? '8' : '4'}
          onChange={e => setOutline({ ...outline, corners: e.target.value === '8' })}
        >
          <option value="8">{t('Mit Ecken')}</option>
          <option value="4">{t('Ohne Ecken')}</option>
        </select>
        <select
          aria-label={t('Konturreferenz')}
          title={t('Form, um die die Kontur gezogen wird')}
          value={outline.reference}
          onChange={e => setOutline({ ...outline, reference: e.target.value as Reference })}
        >
          <option value="layer">{t('Ebene')}</option>
          <option value="composite">{t('Sichtbar')}</option>
        </select>
        <button
          className="button small"
          disabled={!pixels.canOutline}
          onClick={pixels.drawOutline}
          title={color ? t('Kontur in der aktiven Farbe zeichnen') : t('Zuerst eine deckende Farbe wählen')}
        >
          {t('Kontur')}
        </button>
      </div>
      <div className="inline-form">
        <span className="replace-from">
          <span
            className={`color-chip${color === 0 ? ' checker' : ''}`}
            style={{ backgroundColor: color ? document.palette[color] : undefined }}
          />
          →
        </span>
        <select
          aria-label={t('Aktive Farbe ersetzen durch')}
          value={Math.min(replacement.color, document.palette.length - 1)}
          onChange={e => setReplacement({ ...replacement, color: Number(e.target.value) })}
        >
          {document.palette.map((c, i) => (
            <option key={i} value={i}>
              {i ? `${i} · ${c}` : t('Transparent')}
            </option>
          ))}
        </select>
        <button className="button small" disabled={!canReplace} onClick={pixels.replaceColor}>
          {t('Ersetzen')}
        </button>
      </div>
      <label>
        {t('Alle entsperrten Ebenen')}
        <input
          type="checkbox"
          checked={replacement.allLayers}
          onChange={e => setReplacement({ ...replacement, allLayers: e.target.checked })}
        />
      </label>
      <label>
        {t('Alle Frames')}
        <input
          type="checkbox"
          checked={replacement.allFrames}
          onChange={e => setReplacement({ ...replacement, allFrames: e.target.checked })}
        />
      </label>
      <p>{t('Beide nutzen die aktive Farbe und bleiben innerhalb der Auswahl.')}</p>
    </details>
  );
}
