import { totalDuration } from '../animation-helpers';
import type { AssetDetail, PixelDocument, ValidationReport } from '../core/types';
import type { AssetSession } from '../hooks/useAssetSession';
import { useT } from '../i18n';
import { Icon } from '../icons';
import { PERSPECTIVES } from '../labels';

/** Facts about the open asset, its pivot and what the service finds odd about its pixels. */
export function AssetDetails({
  detail,
  document,
  validation,
  editable,
  apply,
  onResize,
  onExport,
}: {
  detail: AssetDetail;
  document: PixelDocument;
  validation: ValidationReport | undefined;
  editable: boolean;
  apply: AssetSession['apply'];
  onResize: () => void;
  onExport: () => void;
}) {
  const t = useT();
  const { pivot } = document;
  const movePivot = (x: number, y: number) => {
    if (x !== pivot.x || y !== pivot.y) void apply([{ op: 'pivot', x, y }], t('Pivot geändert'));
  };
  const issues = validation?.issues ?? [];
  return (
    <section className="inspector-section asset-details">
      <div className="section-heading">
        <span>{t('ASSET-DETAILS')}</span>
      </div>
      <dl className="facts">
        <div>
          <dt>{t('Auflösung')}</dt>
          <dd>
            <button
              className="link-button"
              disabled={!editable}
              onClick={onResize}
              title={t('Leinwandgröße ändern oder zuschneiden')}
            >
              {document.width} × {document.height}
            </button>
          </dd>
        </div>
        <div>
          <dt>{t('Farben verwendet')}</dt>
          <dd>
            {validation?.colorCount ?? 0} / {document.maxColors}
          </dd>
        </div>
        <div>
          <dt>Frames</dt>
          <dd>
            {document.frames.length}
            {document.frames.length > 1 && ` · ${totalDuration(document.frames)} ms`}
          </dd>
        </div>
        <div>
          <dt>{t('Perspektive')}</dt>
          <dd>{t(PERSPECTIVES[detail.asset.style.perspective])}</dd>
        </div>
        <div>
          <dt>{t('Licht')}</dt>
          <dd>{detail.asset.style.lighting === 'upper-left' ? t('Links oben') : detail.asset.style.lighting}</dd>
        </div>
      </dl>
      <div className="pivot-fields">
        <span>{t('Pivot (px)')}</span>
        <input
          type="number"
          aria-label="Pivot X"
          min="0"
          max={document.width}
          step="0.5"
          key={`x-${pivot.x}`}
          defaultValue={pivot.x}
          disabled={!editable}
          onBlur={e => movePivot(Number(e.target.value), pivot.y)}
        />
        <input
          type="number"
          aria-label="Pivot Y"
          min="0"
          max={document.height}
          step="0.5"
          key={`y-${pivot.y}`}
          defaultValue={pivot.y}
          disabled={!editable}
          onBlur={e => movePivot(pivot.x, Number(e.target.value))}
        />
      </div>
      {issues.length > 0 && (
        <details className="validation-details">
          <summary>
            {issues.length > 1 ? t('{count} Prüfhinweise', { count: issues.length }) : t('1 Prüfhinweis')}
          </summary>
          {issues.map((issue, i) => (
            <p key={i} className={issue.severity}>
              {issue.message}
            </p>
          ))}
        </details>
      )}
      <button className="button small wide export-details" onClick={onExport}>
        <Icon name="export" size={13} /> {t('Exportieren …')}
      </button>
    </section>
  );
}
