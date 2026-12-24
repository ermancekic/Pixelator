import { useState } from 'react';
import type { CSSProperties } from 'react';
import { tagHue } from '../animation-helpers';
import { MAX_NAME, MAX_TAGS } from '../core/limits';
import type { AnimationTag, AnimationTagInput, PixelDocument, TagDirection } from '../core/types';
import { useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { TAG_DIRECTIONS } from '../labels';
import { Dialog, DialogHeading, FormError } from './Dialog';
import type { DialogControl } from './Dialog';

/** Editable copy of the tag list; frame numbers are shown one-based like the timeline. */
export function TagsDialog({
  control,
  doc,
  revisionId,
  frameIndex,
  error,
  busy,
  onSave,
}: {
  control: DialogControl;
  doc: PixelDocument;
  revisionId: string;
  frameIndex: number;
  error: string;
  busy: boolean;
  onSave: (tags: AnimationTagInput[]) => void;
}) {
  const t = useT();
  const [source, setSource] = useState(revisionId);
  const stale = source !== revisionId;
  const [tags, setTags] = useState<AnimationTag[]>(doc.tags);
  const update = (index: number, change: Partial<AnimationTag>) =>
    setTags(list => list.map((tag, i) => (i === index ? { ...tag, ...change } : tag)));
  const names = tags.map(tag => tag.name.trim());
  const invalid = names.some((name, i) => !name || names.indexOf(name) !== i) || tags.some(tag => tag.from > tag.to);
  const frameOptions = doc.frames.map((frame, i) => (
    <option key={frame.id} value={i}>
      {i + 1}
    </option>
  ));
  return (
    <Dialog name="tags" className="tags-modal" control={control}>
      <DialogHeading closeLabel={t('Tags schließen')}>
        <h2 id="tags-title">{t('Animations-Tags')}</h2>
      </DialogHeading>
      <FormError message={error} />
      <form
        onSubmit={event => {
          event.preventDefault();
          if (!stale && !invalid && !busy) onSave(tags.map(tag => ({ ...tag, name: tag.name.trim() })));
        }}
      >
        <p>
          {t(
            'Tags benennen Frame-Bereiche, zum Beispiel idle oder walk. Sie erscheinen im Sprite-Sheet-JSON und als Unity-Clips.',
          )}
        </p>
        {stale && (
          <p className="form-error" role="alert">
            {t('Das Asset wurde geändert. Lade die aktuellen Tags, bevor du weiterarbeitest.')}{' '}
            <button
              type="button"
              className="button small"
              onClick={() => {
                setTags(doc.tags);
                setSource(revisionId);
              }}
            >
              {t('Tags neu laden')}
            </button>
          </p>
        )}
        <div className="tag-rows">
          {!tags.length && <p className="empty-small">{t('Noch keine Tags.')}</p>}
          {tags.map((tag, i) => (
            <div className="tag-row" key={i} style={{ '--tag-hue': tagHue(tag.name) } as CSSProperties}>
              <input
                aria-label={t('Name von Tag {number}', { number: i + 1 })}
                value={tag.name}
                maxLength={MAX_NAME}
                onChange={event => update(i, { name: event.target.value })}
              />
              <select
                aria-label={t('Erster Frame')}
                value={tag.from}
                onChange={event => update(i, { from: Number(event.target.value) })}
              >
                {frameOptions}
              </select>
              <span>–</span>
              <select
                aria-label={t('Letzter Frame')}
                value={tag.to}
                onChange={event => update(i, { to: Number(event.target.value) })}
              >
                {frameOptions}
              </select>
              <select
                aria-label={t('Richtung')}
                value={tag.direction}
                onChange={event => update(i, { direction: event.target.value as TagDirection })}
              >
                {(Object.keys(TAG_DIRECTIONS) as TagDirection[]).map(direction => (
                  <option key={direction} value={direction}>
                    {t(TAG_DIRECTIONS[direction])}
                  </option>
                ))}
              </select>
              <label className="inline-check">
                <input
                  type="checkbox"
                  checked={tag.loop}
                  onChange={event => update(i, { loop: event.target.checked })}
                />{' '}
                {t('Schleife')}
              </label>
              <IconButton
                type="button"
                icon="trash"
                label={t('Tag {name} entfernen', { name: tag.name || i + 1 })}
                onClick={() => setTags(list => list.filter((_, j) => j !== i))}
              />
            </div>
          ))}
        </div>
        <button
          type="button"
          className="button small"
          disabled={tags.length >= MAX_TAGS}
          onClick={() =>
            setTags(list => [
              ...list,
              { name: `tag-${list.length + 1}`, from: frameIndex, to: frameIndex, direction: 'forward', loop: true },
            ])
          }
        >
          <Icon name="plus" size={14} /> {t('Tag für aktuellen Frame')}
        </button>
        {invalid && (
          <p className="form-error" role="alert">
            {t('Jeder Tag braucht einen eindeutigen Namen und einen Bereich mit erstem ≤ letztem Frame.')}
          </p>
        )}
        <div className="modal-actions">
          <button className="button" type="button" onClick={control.close} disabled={busy}>
            {t('Abbrechen')}
          </button>
          <button className="button primary" type="submit" disabled={busy || stale || invalid}>
            <Icon name="check" size={16} />
            {t('Tags speichern')}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
