import { useT } from '../i18n';
import { Icon } from '../icons';

/** What the stage shows while no asset is open. */
export function EmptyStage({ hasProject, onCreate }: { hasProject: boolean; onCreate: () => void }) {
  const t = useT();
  return (
    <div className="studio-empty">
      <span className="empty-mark">
        <i />
        <i />
        <i />
        <i />
        <Icon name="spark" size={36} />
      </span>
      <h2>{t('Kein Asset ausgewählt')}</h2>
      <button className="button primary" onClick={onCreate}>
        <Icon name="plus" /> {hasProject ? t('Asset erstellen') : t('Projekt erstellen')}
      </button>
    </div>
  );
}
