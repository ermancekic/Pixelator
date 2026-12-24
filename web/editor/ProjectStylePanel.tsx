import type { Perspective, PixelStyle, Project, ProjectStyle } from '../core/types';
import { useT } from '../i18n';
import { Icon } from '../icons';
import { PERSPECTIVES, STYLE_PRESETS } from '../labels';

/** The style new assets of the project start with. */
export function ProjectStylePanel({
  project,
  presets,
  busy,
  onChange,
}: {
  project: Project;
  presets: Record<PixelStyle, ProjectStyle> | null;
  busy: boolean;
  onChange: (style: ProjectStyle) => void;
}) {
  const t = useT();
  const { style } = project;
  return (
    <section className="inspector-section project-style">
      <details className="compact-details">
        <summary>
          {t('Projektstil')} <span className="preset-badge">{style.preset}</span>
        </summary>
        <p>{t('Vorgabe für neue Assets. Bestehende Assets behalten ihren Stil.')}</p>
        <label>
          {t('Stilprofil')}
          <select
            aria-label={t('Projekt-Stilprofil')}
            value={style.preset}
            disabled={busy}
            onChange={e => {
              const preset = e.target.value as PixelStyle;
              if (presets) onChange({ ...presets[preset], width: style.width, height: style.height });
            }}
          >
            {STYLE_PRESETS.map(p => (
              <option key={p}>{p}</option>
            ))}
          </select>
        </label>
        <label>
          {t('Perspektive')}
          <select
            value={style.perspective}
            disabled={busy}
            onChange={e => onChange({ ...style, perspective: e.target.value as Perspective })}
          >
            {Object.entries(PERSPECTIVES).map(([value, label]) => (
              <option key={value} value={value}>
                {t(label)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t('Palette sperren')}
          <input
            type="checkbox"
            checked={style.paletteLocked}
            disabled={busy}
            onChange={e => onChange({ ...style, paletteLocked: e.target.checked })}
          />
        </label>
        <a className="button small" href={`/api/projects/${project.id}/export`}>
          <Icon name="download" size={13} /> {t('Projekt exportieren')}
        </a>
      </details>
    </section>
  );
}
