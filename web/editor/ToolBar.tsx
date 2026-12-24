import type { AssetSession } from '../hooks/useAssetSession';
import type { Drawing } from '../hooks/useDrawing';
import type { Commands } from '../hooks/useShortcuts';
import type { Tools, WrapMode } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { IconButton } from '../icons';
import { MAX_ZOOM, MIN_ZOOM } from '../view-helpers';
import { Choice, ToolOptions } from './ToolOptions';

/** The bar above the canvas: undo and clipboard, the options of the tool, then selection, seamless mode, grid and zoom. */
export function ToolBar({
  session: { document, activeLayer, editable, canUndo, canRedo },
  tools,
  drawing: { selection, setSelection },
  zoom,
  grid,
  commands,
  onPaste,
}: {
  session: AssetSession;
  tools: Tools;
  drawing: Drawing;
  zoom: number;
  grid: boolean;
  commands: Commands;
  onPaste: () => void;
}) {
  const t = useT();
  return (
    <div className="editor-toolbar">
      <div className="toolbar-history">
        <IconButton icon="undo" label={t('Rückgängig (Strg+Z)')} onClick={commands.undo} disabled={!canUndo} />
        <IconButton
          icon="redo"
          label={t('Wiederholen (Strg+Umschalt+Z)')}
          onClick={commands.redo}
          disabled={!canRedo}
        />
        <IconButton
          icon="copy"
          label={t('Kopieren (Strg+C)')}
          onClick={commands.copy}
          disabled={!document || !activeLayer}
        />
        <IconButton
          icon="paste"
          label={t('Einfügen (Strg+V, als neue Ebene: Strg+Umschalt+V)')}
          onClick={onPaste}
          disabled={!editable}
        />
      </div>
      <span className="toolbar-divider" />
      <ToolOptions tools={tools} />
      <div className="bar-end">
        {selection && (
          <button className="chip" onClick={() => setSelection(null)}>
            {selection.rect.width} × {selection.rect.height} {selection.mask ? t('Freiform') : t('Auswahl')}{' '}
            <span>×</span>
          </button>
        )}
        <Choice
          text={t('Nahtlos')}
          label={t('Nahtlos zeichnen')}
          title={t(
            'Nahtlos zeichnen: Striche und Formen laufen über den Rand auf der Gegenseite weiter; die Umgebung zeigt die Wiederholung',
          )}
          value={tools.seamless}
          onChange={value => tools.set({ seamless: value as WrapMode })}
          disabled={!document}
        >
          <option value="off">{t('aus')}</option>
          <option value="x">{t('waagerecht')}</option>
          <option value="y">{t('senkrecht')}</option>
          <option value="both">{t('beide')}</option>
        </Choice>
        <IconButton
          icon="grid"
          label={t('Pixelraster ein-/ausblenden (Umschalt+G)')}
          active={grid}
          onClick={commands.grid}
        />
        <span className="toolbar-divider" />
        <button
          className="zoom-button"
          onClick={commands['zoom-out']}
          disabled={!document || zoom === MIN_ZOOM}
          aria-label={t('Verkleinern (−)')}
        >
          −
        </button>
        <button
          className="zoom-value"
          aria-label={t('Ansicht einpassen (F oder 0)')}
          title={t('Einpassen (F oder 0) · Originalgröße: 1')}
          onClick={commands.fit}
          disabled={!document}
        >
          {zoom * 100}%
        </button>
        <button
          className="zoom-button"
          onClick={commands['zoom-in']}
          disabled={!document || zoom === MAX_ZOOM}
          aria-label={t('Vergrößern (+)')}
        >
          +
        </button>
        <span className="toolbar-divider" />
        <IconButton icon="keyboard" label={t('Tastenkürzel (?)')} onClick={commands.help} />
      </div>
    </div>
  );
}
