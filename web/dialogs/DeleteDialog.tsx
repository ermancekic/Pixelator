import { useT } from '../i18n';
import { Icon } from '../icons';
import { Dialog, FormError } from './Dialog';
import type { DialogControl } from './Dialog';

/** The last question before an asset or project is gone for good. */
export function DeleteDialog({
  control,
  what,
  name,
  error,
  busy,
  ready,
  onDelete,
}: {
  control: DialogControl;
  what: 'project' | 'asset';
  name: string;
  error: string;
  busy: boolean;
  ready: boolean;
  onDelete: () => void;
}) {
  const t = useT();
  return (
    <Dialog name="delete" control={control}>
      <h2 id="delete-title">{what === 'project' ? t('Projekt löschen?') : t('Asset löschen?')}</h2>
      <p>
        {what === 'project'
          ? t('„{name}“ und alle zugehörigen Assets, Revisionen und Aufträge werden endgültig gelöscht.', { name })
          : t(
              '„{name}“ samt Revisionen und zugehörigen Aufträgen wird endgültig gelöscht. Varianten bleiben erhalten.',
              { name },
            )}
      </p>
      <p>{t('Das lässt sich nicht rückgängig machen.')}</p>
      <FormError message={error} />
      <div className="modal-actions">
        <button className="button" autoFocus onClick={control.close} disabled={busy}>
          {t('Abbrechen')}
        </button>
        <button className="button danger" disabled={!ready} onClick={onDelete}>
          <Icon name="trash" size={16} />
          {busy ? t('Wird gelöscht …') : t('Endgültig löschen')}
        </button>
      </div>
    </Dialog>
  );
}
