import type { AssetSession } from '../hooks/useAssetSession';
import { useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { ASSET_TYPES } from '../labels';

/** Name and facts of the open asset with the commands for the asset as a whole. */
export function EditorHeading({
  session: { detail, document, editable },
  occupied,
  onResize,
  onDelete,
  onVariant,
  onExport,
}: {
  session: AssetSession;
  occupied: boolean;
  onResize: () => void;
  onDelete: () => void;
  onVariant: () => void;
  onExport: () => void;
}) {
  const t = useT();
  return (
    <div className="editor-heading">
      <div className="asset-heading">
        <span className="document-icon">
          <Icon name="rect" />
        </span>
        <div>
          <h1>{detail?.asset.name ?? t('Pixeleditor')}</h1>
          {detail && (
            <span>
              {t(ASSET_TYPES[detail.asset.type])} <span className="sub-dot">·</span> {document?.width} ×{' '}
              {document?.height} px <span className="sub-dot">·</span> {detail.asset.style.preset}
            </span>
          )}
        </div>
      </div>
      <div className="heading-actions">
        <IconButton
          icon="crop"
          label={t('Leinwandgröße ändern oder zuschneiden')}
          disabled={!editable}
          onClick={onResize}
        />
        <IconButton icon="trash" label={t('Asset löschen')} disabled={!detail || occupied} onClick={onDelete} />
        <IconButton icon="copy" label={t('Variante erstellen')} disabled={!detail || occupied} onClick={onVariant} />
        <button
          className="button export-button"
          disabled={!detail}
          onClick={onExport}
          aria-haspopup="dialog"
          title={t('Bild, Sprite-Sheet, GIF, Tileset und mehr (Strg+S)')}
        >
          <Icon name="export" size={16} /> {t('Exportieren')}
        </button>
      </div>
    </div>
  );
}
