import type { Activity } from '../hooks/useActivity';
import type { DialogKind } from '../hooks/useDialogs';
import type { Library } from '../hooks/useLibrary';
import { msg, useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { ASSET_TYPES } from '../labels';
import { ResizablePanel } from '../ResizablePanel';

const FILTERS = [
  ['', msg('Alle')],
  ['character', msg('Charaktere')],
  ['item', 'Items'],
  ['prop', 'Props'],
  ['ui', 'UI'],
  ['tileset', 'Tiles'],
];

/** The project switch and the assets of the project, with search and type filter. */
export function LibraryPanel({
  library,
  activity: { busy, loading },
  openAssetId,
  openDialog,
  onOpen,
  onShowDialog,
  onCreate,
  onImportImage,
  onImportProject,
}: {
  library: Library;
  activity: Activity;
  openAssetId: string | undefined;
  openDialog: DialogKind | null;
  onOpen: (assetId: string) => void;
  onShowDialog: (kind: 'projects' | 'delete-project') => void;
  onCreate: (kind: 'project' | 'asset') => void;
  onImportImage: () => void;
  onImportProject: () => void;
}) {
  const t = useT();
  const { project, assets, filter, setFilter } = library;
  return (
    <ResizablePanel
      as="aside"
      id="library"
      label={t('Assetbibliothek')}
      className="library"
      edge="right"
      minSize={190}
      flexiblePanel=".editor"
    >
      <div className="library-top">
        <div className="project-picker">
          <button
            className="project-switch"
            onClick={() => onShowDialog('projects')}
            aria-haspopup="dialog"
            aria-expanded={openDialog === 'projects'}
            title={t('Projekt wechseln')}
          >
            <Icon name="folder" />
            <span>{project?.name ?? t('Noch kein Projekt')}</span>
            <Icon name="selector" size={15} />
          </button>
          <IconButton icon="plus" label={t('Projekt erstellen')} onClick={() => onCreate('project')} disabled={busy} />
          <IconButton
            icon="trash"
            label={t('Projekt löschen')}
            onClick={() => onShowDialog('delete-project')}
            disabled={busy || loading || !project}
          />
        </div>
        <div className="library-title">
          <h2>Assets</h2>
          <span className="count">{assets.length}</span>
        </div>
        <label className="search-field">
          <Icon name="search" size={16} />
          <input
            placeholder={t('Assets durchsuchen …')}
            aria-label={t('Assets durchsuchen')}
            value={filter.search}
            onChange={e => setFilter({ ...filter, search: e.target.value })}
          />
        </label>
        <div className="filter-tabs" aria-label={t('Assettyp filtern')}>
          {FILTERS.map(([value, label]) => (
            <button
              key={value}
              className={filter.type === value ? 'selected' : ''}
              onClick={() => setFilter({ ...filter, type: value })}
            >
              {t(label)}
            </button>
          ))}
        </div>
      </div>
      <div className="asset-list">
        {!assets.length && (
          <div className="library-empty">
            <Icon name="layers" size={30} />
            <p>{filter.search || filter.type ? t('Keine passenden Assets') : t('Noch keine Assets')}</p>
          </div>
        )}
        {assets.map(a => (
          <button
            key={a.id}
            className={`asset-card${openAssetId === a.id ? ' selected' : ''}`}
            onClick={() => onOpen(a.id)}
            disabled={busy}
          >
            <span className="asset-thumb checker">
              <img
                src={`/api/assets/${a.id}/thumbnail?revisionId=${a.headRevisionId}`}
                alt=""
                loading="lazy"
                decoding="async"
              />
            </span>
            <span className="asset-description">
              <strong>{a.name}</strong>
              <span>
                {t(ASSET_TYPES[a.type])} <i /> {a.style.width} × {a.style.height}
              </span>
            </span>
            <span className="asset-active-dot" />
          </button>
        ))}
      </div>
      <div className="library-bottom">
        <button className="button primary wide" onClick={() => onCreate(project ? 'asset' : 'project')} disabled={busy}>
          <Icon name="plus" />
          {project ? t('Neues Asset') : t('Projekt erstellen')}
        </button>
        <div className="split-actions">
          <button onClick={onImportImage} disabled={!project || busy} title={t('PNG oder Aseprite-Datei')}>
            <Icon name="import" size={15} /> {t('Bild importieren')}
          </button>
          <button onClick={onImportProject} disabled={busy} title={t('Pixelator-Projekt importieren')}>
            <Icon name="folder" size={15} />
          </button>
        </div>
      </div>
    </ResizablePanel>
  );
}
