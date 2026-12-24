import { useEffect, useRef, useState } from 'react';
import { readPalette } from '../core/palette-formats';
import { t } from '../i18n';
import type { AssetSession } from './useAssetSession';
import type { Messages } from './useMessages';

export type PaletteEditor = ReturnType<typeof usePalette>;

const HEX = /^#[0-9a-f]{6}$/i;

/** Drafts of the active color and of the whole palette. They live here so hiding the inspector does not lose them. */
export function usePalette(
  { document, editable: assetEditable, apply }: AssetSession,
  color: number,
  { flash, setError }: Messages,
) {
  const [text, setText] = useState('');
  const [draft, setDraft] = useState('');
  const details = useRef<HTMLDetailsElement>(null);
  const colors = document?.palette.join(',');
  const current = document?.palette[color] ?? '';
  const editable = assetEditable && !document?.paletteLocked;
  const changed = draft.toUpperCase() !== current.toUpperCase();

  useEffect(() => {
    if (document) setText(document.palette.slice(1).join(', '));
  }, [colors]);
  useEffect(() => setDraft(current), [colors, color]);

  return {
    details,
    editable,
    text,
    setText,
    draft,
    setDraft,
    /** The draft as far as the color picker can show it. */
    pickerColor: HEX.test(draft) ? draft : current,
    canSaveColor: editable && changed,
    saveColor: () => {
      if (!document || !color || !editable || !changed) return;
      if (!HEX.test(draft)) {
        setError(t('Verwende eine Hexfarbe im Format #RRGGBB.'));
        return;
      }
      void apply([{ op: 'palette', colors: document.palette.with(color, draft) }], t('Palettenfarbe geändert'));
    },
    applyText: (remap: 'index' | 'nearest') => {
      const palette = ['#00000000', ...text.split(/[\s,;]+/).filter(Boolean)];
      void apply(
        [{ op: 'palette', colors: palette, ...(remap === 'nearest' ? { remap } : {}) }],
        remap === 'nearest' ? t('Palette zugeordnet') : t('Palette geändert'),
      );
    },
    /** Puts the colors of a palette file into the draft; the user then chooses how to apply them. */
    loadFile: async (file: File) => {
      if (!document) return;
      try {
        const loaded = readPalette(await file.text());
        if (!loaded.length) throw new Error(t('Die Datei enthält keine Farben.'));
        if (loaded.length > document.maxColors)
          throw new Error(
            t('Die Palette hat {count} Farben; dieses Asset erlaubt höchstens {max}.', {
              count: loaded.length,
              max: document.maxColors,
            }),
          );
        setText(loaded.join(', '));
        if (details.current) details.current.open = true;
        flash(t('{count} Farben geladen. Jetzt übernehmen oder Pixel zuordnen.', { count: loaded.length }));
      } catch (e) {
        setError((e as Error).message.replace(/^[A-Z_]+: /, ''));
      }
    },
  };
}
