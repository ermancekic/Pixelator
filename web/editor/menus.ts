import { MAX_FRAMES } from '../core/limits';
import type { Project } from '../core/types';
import type { Activity } from '../hooks/useActivity';
import type { AssetSession } from '../hooks/useAssetSession';
import type { Clipboard } from '../hooks/useClipboard';
import type { DialogKind } from '../hooks/useDialogs';
import type { Drawing } from '../hooks/useDrawing';
import type { Frames } from '../hooks/useFrames';
import type { Layers } from '../hooks/useLayers';
import type { Pixels } from '../hooks/usePixels';
import type { ViewSetting } from '../hooks/useSettings';
import type { Commands } from '../hooks/useShortcuts';
import { t } from '../i18n';
import type { Menu } from '../MenuBar';
import { resetPanelSizes } from '../settings';
import type { Settings } from '../settings';
import { MAX_ZOOM, MIN_ZOOM } from '../view-helpers';

const DOCS_URL = 'https://github.com/ermancekic/Pixelator/tree/main/docs';

/** The menu bar names the commands of the toolbars, panels and shortcuts in one place, like a desktop editor. */
export function editorMenus({
  commands,
  session,
  activity,
  project,
  frames,
  layers,
  pixels,
  drawing,
  clipboard,
  zoom,
  settings,
  onToggle,
  onDialog,
  onImportImage,
  onImportProject,
}: {
  commands: Commands;
  session: AssetSession;
  activity: Activity;
  project: Project | undefined;
  frames: Frames;
  layers: Layers;
  pixels: Pixels;
  drawing: Drawing;
  clipboard: Clipboard;
  zoom: number;
  settings: Settings;
  onToggle: (setting: ViewSetting) => void;
  onDialog: (kind: DialogKind) => void;
  onImportImage: () => void;
  onImportProject: () => void;
}): Menu[] {
  const { document, detail, editable, canDraw } = session;
  const { busy } = activity;
  const occupied = busy || activity.loading;
  const canAddFrame = editable && (document?.frames.length ?? MAX_FRAMES) < MAX_FRAMES;
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  const keys = (key: string, shift = false) =>
    mac ? `${shift ? '⇧' : ''}⌘${key}` : `${t('Strg')}+${shift ? `${t('Umschalt')}+` : ''}${key}`;
  const shifted = (key: string) => (mac ? `⇧${key}` : `${t('Umschalt')}+${key}`);
  return [
    {
      id: 'file',
      label: t('Datei'),
      items: [
        { label: t('Neues Asset …'), disabled: !project || busy, action: () => onDialog('asset') },
        { label: t('Neues Projekt …'), disabled: busy, action: () => onDialog('project') },
        { label: t('Projekte …'), action: () => onDialog('projects') },
        'separator',
        { label: t('Bild importieren …'), disabled: !project || busy, action: onImportImage },
        { label: t('Projekt importieren …'), disabled: busy, action: onImportProject },
        'separator',
        { label: t('Exportieren …'), shortcut: keys('S'), disabled: !detail, action: commands.export },
        {
          label: t('Projekt exportieren'),
          disabled: !project,
          action: () => {
            if (project) window.location.assign(`/api/projects/${project.id}/export`);
          },
        },
        'separator',
        { label: t('Einstellungen …'), shortcut: keys(','), action: commands.settings },
      ],
    },
    {
      id: 'edit',
      label: t('Bearbeiten'),
      items: [
        { label: t('Rückgängig'), shortcut: keys('Z'), disabled: !session.canUndo, action: commands.undo },
        { label: t('Wiederholen'), shortcut: keys('Z', true), disabled: !session.canRedo, action: commands.redo },
        'separator',
        { label: t('Ausschneiden'), shortcut: keys('X'), disabled: !canDraw, action: commands.cut },
        {
          label: t('Kopieren'),
          shortcut: keys('C'),
          disabled: !document || !session.activeLayer,
          action: commands.copy,
        },
        {
          label: t('Sichtbare Ebenen kopieren'),
          shortcut: keys('C', true),
          disabled: !document,
          action: commands['copy-merged'],
        },
        {
          label: t('Einfügen'),
          shortcut: keys('V'),
          disabled: !editable,
          action: () => void clipboard.paste(false),
        },
        {
          label: t('Als neue Ebene einfügen'),
          shortcut: keys('V', true),
          disabled: !editable,
          action: () => void clipboard.paste(true),
        },
        'separator',
        { label: t('Alles auswählen'), shortcut: keys('A'), disabled: !document, action: commands['select-all'] },
        {
          label: t('Auswahl aufheben'),
          shortcut: keys('D'),
          disabled: !drawing.selection,
          action: commands.deselect,
        },
        {
          label: t('Auswahl löschen'),
          shortcut: t('Entf'),
          disabled: !drawing.selection || !canDraw,
          action: commands.delete,
        },
      ],
    },
    {
      id: 'view',
      label: t('Ansicht'),
      items: [
        {
          label: t('Vergrößern'),
          shortcut: '+',
          disabled: !document || zoom === MAX_ZOOM,
          action: commands['zoom-in'],
        },
        {
          label: t('Verkleinern'),
          shortcut: '−',
          disabled: !document || zoom === MIN_ZOOM,
          action: commands['zoom-out'],
        },
        { label: t('Einpassen'), shortcut: 'F', disabled: !document, action: commands.fit },
        { label: t('Originalgröße'), shortcut: '1', disabled: !document, action: commands['actual-size'] },
        'separator',
        { label: t('Pixelraster'), shortcut: shifted('G'), checked: settings.showGrid, action: commands.grid },
        { label: t('Kachelraster'), checked: settings.showTileGrid, action: () => onToggle('showTileGrid') },
        {
          label: t('Zwiebelhaut'),
          shortcut: shifted('O'),
          checked: frames.onionVisible,
          disabled: !frames.animated,
          action: commands.onion,
        },
        'separator',
        {
          label: t('Assetbibliothek'),
          shortcut: keys('B'),
          checked: settings.showLibrary,
          action: commands['toggle-library'],
        },
        { label: t('Eigenschaften'), checked: settings.showInspector, action: () => onToggle('showInspector') },
        {
          label: t('Animationsleiste'),
          shortcut: keys('J'),
          checked: settings.showTimeline,
          action: commands['toggle-timeline'],
        },
        'separator',
        { label: t('Fensteraufteilung zurücksetzen'), action: resetPanelSizes },
      ],
    },
    {
      id: 'image',
      label: t('Bild'),
      items: [
        { label: t('Leinwandgröße …'), disabled: !editable, action: () => onDialog('canvas') },
        'separator',
        { label: t('Horizontal spiegeln'), disabled: !canDraw, action: () => pixels.flip('x') },
        { label: t('Vertikal spiegeln'), disabled: !canDraw, action: () => pixels.flip('y') },
        { label: t('90 Grad drehen'), disabled: !canDraw, action: pixels.rotate },
        { label: t('Um halbe Größe versetzen'), disabled: !pixels.canShift, action: pixels.shiftHalf },
        { label: t('Kontur zeichnen'), disabled: !pixels.canOutline, action: pixels.drawOutline },
        'separator',
        { label: t('Variante erstellen …'), disabled: !detail || occupied, action: () => onDialog('variant') },
        { label: t('Asset löschen …'), disabled: !detail || occupied, action: () => onDialog('delete-asset') },
      ],
    },
    {
      id: 'layer',
      label: t('Ebene'),
      items: [
        { label: t('Neue Ebene'), disabled: !layers.canAdd, action: () => void layers.add() },
        { label: t('Ebene duplizieren'), disabled: !layers.canDuplicate, action: () => void layers.duplicate() },
        {
          label: t('Mit Ebene darunter zusammenführen'),
          disabled: !layers.canMergeDown,
          action: () => void layers.mergeDown(),
        },
        {
          label: t('Sichtbare Ebenen zusammenführen'),
          disabled: !layers.canFlatten,
          action: () => void layers.flatten(),
        },
        'separator',
        { label: t('Ebene löschen'), disabled: !layers.canRemove, action: layers.remove },
      ],
    },
    {
      id: 'animation',
      label: t('Animation'),
      items: [
        {
          label: frames.playing ? t('Anhalten') : t('Abspielen'),
          shortcut: 'K',
          disabled: !frames.animated,
          action: commands.play,
        },
        {
          label: t('Vorheriger Frame'),
          shortcut: ',',
          disabled: !frames.animated,
          action: commands['previous-frame'],
        },
        { label: t('Nächster Frame'), shortcut: '.', disabled: !frames.animated, action: commands['next-frame'] },
        'separator',
        { label: t('Leeren Frame einfügen'), disabled: !canAddFrame, action: frames.add },
        { label: t('Frame duplizieren'), disabled: !canAddFrame, action: frames.duplicate },
        { label: t('Frame löschen'), disabled: !editable || !frames.animated, action: frames.remove },
        'separator',
        { label: t('Tags bearbeiten …'), disabled: !editable, action: () => onDialog('tags') },
      ],
    },
    {
      id: 'help',
      label: t('Hilfe'),
      items: [
        { label: t('Tastenkürzel'), shortcut: '?', action: commands.help },
        { label: t('MCP-Server …'), action: () => onDialog('mcp') },
        'separator',
        { label: t('Dokumentation'), action: () => window.open(DOCS_URL, '_blank', 'noopener') },
        { label: t('Über Pixelator'), action: () => onDialog('about') },
      ],
    },
  ];
}
