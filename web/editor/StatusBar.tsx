import { tileAt } from '../core/tiles';
import type { AssetSession } from '../hooks/useAssetSession';
import { useT } from '../i18n';
import { wrapped } from '../view-helpers';
import type { Point } from '../view-helpers';

/** What the editor is doing, where the pointer is and how much the asset holds. */
export function StatusBar({
  session: { document, detail, preview, validation },
  busy,
  cursor,
}: {
  session: AssetSession;
  busy: boolean;
  cursor: Point | null;
}) {
  const t = useT();
  const state = busy ? t('Wird gespeichert …') : preview ? t('Zeichnen …') : detail ? t('Gespeichert') : t('Bereit');
  let position = 'X — · Y —';
  if (cursor && document) {
    const x = wrapped(cursor.x, document.width),
      y = wrapped(cursor.y, document.height);
    position = `X ${x} · Y ${y}`;
    if (document.tileset) position += ` · ${t('Kachel')} ${tileAt(document.tileset, document.width, x, y)}`;
  }
  return (
    <div className="status-bar">
      <span>
        <span className={`status-dot${busy ? ' saving' : ''}`} />
        {state}
      </span>
      <span>
        {position}
        <i />
        {t(document?.layers.length === 1 ? '1 Ebene' : '{count} Ebenen', { count: document?.layers.length ?? 0 })}
        <i />
        {t(validation?.colorCount === 1 ? '1 Farbe' : '{count} Farben', { count: validation?.colorCount ?? 0 })}
      </span>
    </div>
  );
}
