import { useState } from 'react';
import type { AssetType, PixelStyle } from '../core/types';
import type { NewAsset } from '../hooks/useAssetSession';
import { useT } from '../i18n';
import { Icon } from '../icons';
import { ASSET_TYPES, STYLE_PRESETS } from '../labels';
import { Dialog, DialogHeading, FormError } from './Dialog';
import type { DialogControl } from './Dialog';

const SIZES = [8, 16, 32, 48, 64];
const TILE_SIZES = [8, 16, 24, 32];
/** Tiles per row and column a new tileset may start with. */
const MAX_TILES = 64;

/** What the next dialog starts with. Name and size belong to one asset only. */
export interface CreateChoices {
  preset: PixelStyle;
  type: AssetType;
  tiles: { size: number; columns: number; rows: number };
}
export const FIRST_CHOICES: CreateChoices = {
  preset: '16-bit',
  type: 'character',
  tiles: { size: 16, columns: 8, rows: 6 },
};

/** Creates a project, an asset or a variant of the open asset. */
export function CreateDialog({
  control,
  kind,
  suggestedName,
  suggestedSize,
  choices,
  onChoose,
  error,
  busy,
  onCreateProject,
  onCreateAsset,
  onCreateVariant,
}: {
  control: DialogControl;
  kind: 'project' | 'asset' | 'variant';
  suggestedName: string;
  suggestedSize: { width: number; height: number };
  choices: CreateChoices;
  onChoose: (choices: CreateChoices) => void;
  error: string;
  busy: boolean;
  onCreateProject: (name: string, preset: PixelStyle) => void;
  onCreateAsset: (asset: NewAsset) => void;
  onCreateVariant: (name: string) => void;
}) {
  const t = useT();
  const [name, setName] = useState(suggestedName);
  const [size, setSize] = useState(suggestedSize);
  const { preset, type, tiles } = choices;
  const setTiles = (changes: Partial<CreateChoices['tiles']>) =>
    onChoose({ ...choices, tiles: { ...tiles, ...changes } });
  const title =
    kind === 'project' ? t('Projekt erstellen') : kind === 'variant' ? t('Variante erstellen') : t('Asset erstellen');
  const submit = () => {
    const trimmed = name.trim();
    if (!trimmed) return;
    if (kind === 'project') onCreateProject(trimmed, preset);
    else if (kind === 'variant') onCreateVariant(trimmed);
    else if (type === 'tileset')
      onCreateAsset({
        name: trimmed,
        type,
        width: tiles.columns * tiles.size,
        height: tiles.rows * tiles.size,
        tileWidth: tiles.size,
        tileHeight: tiles.size,
      });
    else onCreateAsset({ name: trimmed, type, ...size });
  };
  return (
    <Dialog name="dialog" control={control}>
      <DialogHeading className="modal-heading" closeLabel={t('Dialog schließen')}>
        <span className="document-icon">
          <Icon name={kind === 'project' ? 'folder' : 'rect'} size={22} />
        </span>
      </DialogHeading>
      <h2 id="dialog-title">{title}</h2>
      {kind === 'variant' && <p>{t('Erstellt eine Kopie des aktuellen Assets.')}</p>}
      <form
        onSubmit={event => {
          event.preventDefault();
          submit();
        }}
      >
        <label>
          {kind === 'project' ? t('Projektname') : t('Assetname')}
          <input
            autoFocus
            value={name}
            onChange={e => setName(e.target.value)}
            maxLength={120}
            required
            disabled={busy}
          />
        </label>
        {kind === 'project' && (
          <label>
            {t('Stilprofil')}
            <select value={preset} onChange={e => onChoose({ ...choices, preset: e.target.value as PixelStyle })}>
              {STYLE_PRESETS.map(p => (
                <option key={p} value={p}>
                  {p}
                </option>
              ))}
            </select>
          </label>
        )}
        {kind === 'asset' && (
          <label>
            {t('Assettyp')}
            <select value={type} onChange={e => onChoose({ ...choices, type: e.target.value as AssetType })}>
              {Object.entries(ASSET_TYPES).map(([value, label]) => (
                <option key={value} value={value}>
                  {t(label)}
                </option>
              ))}
            </select>
          </label>
        )}
        {kind === 'asset' && type === 'tileset' && (
          <>
            <div className="option-buttons">
              {TILE_SIZES.map(value => (
                <button
                  type="button"
                  className={tiles.size === value ? 'selected' : ''}
                  key={value}
                  onClick={() => setTiles({ size: value })}
                >
                  {value}×{value} px
                </button>
              ))}
            </div>
            <div className="form-row">
              <NumberField
                label={t('Spalten')}
                max={MAX_TILES}
                value={tiles.columns}
                onChange={columns => setTiles({ columns })}
              />
              <span>×</span>
              <NumberField
                label={t('Zeilen')}
                max={MAX_TILES}
                value={tiles.rows}
                onChange={rows => setTiles({ rows })}
              />
            </div>
            <p className="form-hint-muted">
              {t(
                '{count} Kacheln à {size} × {size} px · Leinwand {width} × {height} px. 8 × 6 reicht für ein Blob-Autotile.',
                {
                  count: tiles.columns * tiles.rows,
                  size: tiles.size,
                  width: tiles.columns * tiles.size,
                  height: tiles.rows * tiles.size,
                },
              )}
            </p>
          </>
        )}
        {kind === 'asset' && type !== 'tileset' && (
          <>
            <div className="option-buttons">
              {SIZES.map(value => (
                <button
                  type="button"
                  className={size.width === value && size.height === value ? 'selected' : ''}
                  key={value}
                  onClick={() => setSize({ width: value, height: value })}
                >
                  {value}×{value}
                </button>
              ))}
            </div>
            <div className="form-row">
              <NumberField label={t('Breite')} value={size.width} onChange={width => setSize({ ...size, width })} />
              <span>×</span>
              <NumberField label={t('Höhe')} value={size.height} onChange={height => setSize({ ...size, height })} />
            </div>
          </>
        )}
        <FormError message={error} />
        <div className="modal-actions">
          <button className="button" type="button" onClick={control.close} disabled={busy}>
            {t('Abbrechen')}
          </button>
          <button className="button primary" disabled={busy || !name.trim()} type="submit">
            <Icon name="plus" size={17} />
            {busy ? t('Wird erstellt …') : title}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function NumberField({
  label,
  value,
  max,
  onChange,
}: {
  label: string;
  value: number;
  max?: number;
  onChange: (value: number) => void;
}) {
  return (
    <label>
      {label}
      <input
        type="number"
        min="1"
        max={max}
        step="1"
        value={value}
        onChange={e => onChange(Number(e.target.value))}
        required
      />
    </label>
  );
}
