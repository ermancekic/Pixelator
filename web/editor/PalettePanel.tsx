import type { PixelDocument } from '../core/types';
import type { PaletteEditor } from '../hooks/usePalette';
import type { Tools } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { ResizablePanel } from '../ResizablePanel';

/** The palette of the open asset: choose, edit, replace, import and export colors. */
export function PalettePanel({
  document,
  palette,
  tools: { color, secondary, set },
  onLoadFile,
  onExport,
}: {
  document: PixelDocument | undefined;
  palette: PaletteEditor;
  tools: Tools;
  onLoadFile: () => void;
  /** Missing while no asset is open. */
  onExport?: () => void;
}) {
  const t = useT();
  return (
    <ResizablePanel
      id="palette"
      label={t('Palette')}
      className="inspector-section palette-section"
      edge="bottom"
      minSize={130}
    >
      <div className="section-heading">
        <span>{t('PALETTE')}</span>
        <span className="muted">
          {t(document?.palette.length === 2 ? '1 FARBE' : '{count} FARBEN', {
            count: document ? document.palette.length - 1 : 0,
          })}
        </span>
      </div>
      <div className="palette-swatches">
        {document?.palette.map((c, i) => (
          <button
            key={i}
            className={`swatch${i === color ? ' selected' : ''}${i === secondary ? ' secondary' : ''}${i === 0 ? ' checker' : ''}`}
            style={{ backgroundColor: i ? c : undefined }}
            aria-label={i ? t('Farbe {index}: {hex}', { index: i, hex: c }) : t('Transparent')}
            aria-pressed={i === color}
            title={`${i ? `${i} · ${c}` : t('Transparent')} · ${t('Rechtsklick: Zweitfarbe')}`}
            onClick={() => set({ color: i })}
            onContextMenu={event => {
              event.preventDefault();
              set({ secondary: i });
            }}
          >
            {i === 0 && <span>╱</span>}
          </button>
        ))}
      </div>
      {document && (
        <div className="palette-current">
          <span
            className={`color-chip${color === 0 ? ' checker' : ''}`}
            style={{ backgroundColor: color ? document.palette[color] : undefined }}
          />
          {color ? (
            <input
              className="hex-input"
              aria-label={t('Hexfarbe')}
              value={palette.draft.toUpperCase()}
              onChange={e => palette.setDraft(e.target.value)}
              onKeyDown={e => {
                if (e.key === 'Enter') palette.saveColor();
              }}
              maxLength={7}
              disabled={!palette.editable}
            />
          ) : (
            <span>{t('TRANSPARENT')}</span>
          )}
          <span className="muted">#{color}</span>
          {color > 0 && (
            <>
              <input
                type="color"
                aria-label={t('Gewählte Palettenfarbe bearbeiten')}
                value={palette.pickerColor}
                disabled={!palette.editable}
                onChange={e => palette.setDraft(e.target.value)}
              />
              <IconButton
                icon="check"
                label={t('Palettenfarbe speichern')}
                disabled={!palette.canSaveColor}
                onClick={palette.saveColor}
              />
            </>
          )}
        </div>
      )}
      {document && (
        <details ref={palette.details} className="compact-details">
          <summary>
            {t('Palette bearbeiten')} {document.paletteLocked && <Icon name="lock" size={12} />}
          </summary>
          <textarea
            aria-label={t('Palettenfarben als Hexwerte')}
            value={palette.text}
            onChange={e => palette.setText(e.target.value)}
            rows={3}
            disabled={!palette.editable}
          />
          <div className="palette-actions">
            <button
              className="button small"
              disabled={!palette.editable}
              onClick={() => palette.applyText('index')}
              title={t('Jeder Farbindex erhält die Farbe an seiner Position')}
            >
              {t('Palette übernehmen')}
            </button>
            <button
              className="button small"
              disabled={!palette.editable}
              onClick={() => palette.applyText('nearest')}
              title={t('Jedes Pixel erhält die ähnlichste Farbe der neuen Palette')}
            >
              {t('Pixel zuordnen')}
            </button>
          </div>
          <p>
            {t(
              'Übernehmen färbt jeden Farbindex global um. Pixel zuordnen sucht für jedes Pixel die ähnlichste neue Farbe.',
            )}
          </p>
          <div className="palette-files">
            <button
              className="button small"
              disabled={!palette.editable}
              onClick={onLoadFile}
              title={t('GIMP (.gpl), JASC (.pal), Lospec/Hex (.hex) oder Paint.NET (.txt)')}
            >
              <Icon name="import" size={13} /> {t('Datei laden …')}
            </button>
            {onExport && (
              <button className="button small" onClick={onExport}>
                <Icon name="export" size={13} /> {t('Exportieren …')}
              </button>
            )}
          </div>
        </details>
      )}
    </ResizablePanel>
  );
}
