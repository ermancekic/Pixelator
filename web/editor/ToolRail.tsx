import type { CSSProperties } from 'react';
import type { PixelDocument } from '../core/types';
import type { Tools } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { IconButton } from '../icons';
import { TOOLS } from '../tools';

/** Swatch of the color pair while no asset is open: the studio's neutral active surface, not a palette color. */
const NO_SWATCH = 'var(--surface-active)';

/** The tools and the color pair beside the canvas. */
export function ToolRail({ document, tools }: { document: PixelDocument | undefined; tools: Tools }) {
  const t = useT();
  const { color, secondary } = tools;
  return (
    <div className="rail" role="toolbar" aria-label={t('Zeichenwerkzeuge')}>
      {TOOLS.map(item => (
        <IconButton
          key={item.id}
          icon={item.icon}
          label={`${t(item.label)} (${item.key})`}
          active={tools.tool === item.id}
          onClick={() => tools.set({ tool: item.id })}
          disabled={!document}
        >
          <span className="rail-key">{item.key}</span>
        </IconButton>
      ))}
      <span className="rail-divider" />
      <button
        className="color-pair"
        onClick={tools.swapColors}
        disabled={!document}
        title={t('Farbe {color} · Zweitfarbe {secondary} · tauschen (X)', { color, secondary })}
        aria-label={t('Farbe {color} und Zweitfarbe {secondary} tauschen (X)', { color, secondary })}
      >
        <span
          className={`secondary-chip${secondary === 0 ? ' checker' : ''}`}
          style={{ backgroundColor: secondary ? document?.palette[secondary] : undefined }}
        />
        <span
          className={`current-color${color === 0 ? ' checker' : ''}`}
          style={{ '--swatch': document?.palette[color] ?? NO_SWATCH } as CSSProperties}
        />
      </button>
    </div>
  );
}
