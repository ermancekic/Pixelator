import { useEffect, useEffectEvent, useRef } from 'react';
import { newId } from '../api';
import { clipPng, copyPixels, imageClip, mapClipColors, pasteOperation, pastePosition, sameClip } from '../clipboard';
import type { ClipImage } from '../clipboard';
import { getFrame, readIndices } from '../core/engine';
import { MAX_LAYERS } from '../core/limits';
import type { Operation } from '../core/types';
import { t } from '../i18n';
import { rectSelection } from '../selection-helpers';
import { isField } from '../view-helpers';
import { fullScope } from './useAssetSession';
import type { AssetSession } from './useAssetSession';
import type { Drawing } from './useDrawing';
import type { Messages } from './useMessages';
import type { Pixels } from './usePixels';
import type { Tools } from './useToolOptions';

export type Clipboard = ReturnType<typeof useClipboard>;

/** Copies pixels between assets and other programs. */
export function useClipboard(
  session: AssetSession,
  { selection, setSelection }: Drawing,
  { clear }: Pixels,
  frameId: string,
  tools: Tools,
  { flash, setError }: Messages,
  /** Whether a dialog is open; pasting then belongs to it. */
  blocked: boolean,
) {
  const { document, activeLayer, layerId, setLayerId, editable, canDraw, apply } = session;
  /** The editor's own copy keeps the position and works without access to the system clipboard. */
  const own = useRef<ClipImage | null>(null);
  const asLayerNext = useRef(false);

  const copy = async ({ merged = false, cut = false } = {}) => {
    if (!document || (!merged && !activeLayer)) return;
    const area = selection ?? rectSelection({ x: 0, y: 0, width: document.width, height: document.height });
    const clip = copyPixels(
      merged ? readIndices(document, undefined, frameId) : getFrame(document, frameId).cels[layerId],
      document.palette,
      document.width,
      area,
    );
    if (clip.colors.every(value => value === null)) {
      flash(t('Keine sichtbaren Pixel zum Kopieren.'));
      return;
    }
    own.current = clip;
    try {
      const blob = await clipPng(clip);
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
    } catch {
      /* Other programs get no image then; the own copy is enough for this editor. */
    }
    if (cut) {
      if (!canDraw) {
        flash(t('Kopiert. Zum Ausschneiden eine sichtbare, entsperrte Ebene wählen.'));
        return;
      }
      await clear(area, t('Ausgeschnitten'));
    }
    flash(cut ? t('Ausgeschnitten') : merged ? t('Sichtbare Ebenen kopiert') : t('Kopiert'));
  };

  const pasteClip = async (clip: ClipImage, asLayer: boolean) => {
    const doc = session.current()?.revision.document;
    if (!doc || !editable) return;
    if (!asLayer && !canDraw) {
      flash(t('Wähle eine sichtbare, entsperrte Ebene oder füge als neue Ebene ein (Strg+Umschalt+V).'));
      return;
    }
    if (asLayer && doc.layers.length >= MAX_LAYERS) {
      setError(t('Höchstens 32 Ebenen.'));
      return;
    }
    const mapped = mapClipColors(clip, doc.palette, doc.maxColors, !doc.paletteLocked);
    const { x, y } = pastePosition(clip, doc.width, doc.height, selection);
    const target = asLayer ? newId() : layerId;
    const placed = pasteOperation(mapped.indices, clip, x, y, doc.width, doc.height, target, frameId);
    if (!placed) {
      flash(t('Nichts einzufügen.'));
      return;
    }
    const operations: Operation[] = [placed.operation];
    if (asLayer) operations.unshift({ op: 'add_layer', id: target, name: t('Eingefügt') });
    if (mapped.added) operations.unshift({ op: 'palette', colors: mapped.palette });
    const saved = await apply(
      operations,
      asLayer ? t('Als Ebene eingefügt') : t('Eingefügt'),
      mapped.added || asLayer ? fullScope(doc) : { layerIds: [layerId], frameIds: [frameId], rect: placed.rect },
    );
    if (!saved) return;
    if (asLayer) setLayerId(target);
    setSelection(placed.selection);
    tools.set({ tool: 'move' });
    const report = [asLayer ? t('Als neue Ebene eingefügt') : t('Eingefügt')];
    if (mapped.added > 1) report.push(t('{count} Farben zur Palette hinzugefügt', { count: mapped.added }));
    else if (mapped.added) report.push(t('1 Farbe zur Palette hinzugefügt'));
    if (mapped.approximated > 1) report.push(t('{count} Farben angenähert', { count: mapped.approximated }));
    else if (mapped.approximated) report.push(t('1 Farbe angenähert'));
    if (placed.cropped) report.push(t('auf die Leinwand zugeschnitten'));
    flash(report.join(' · '));
  };
  /** An image the editor itself copied comes back as its own copy, which still knows its position. */
  const recognize = async (image: Blob) => {
    const clip = await imageClip(image);
    return own.current && sameClip(clip, own.current) ? own.current : clip;
  };
  const paste = async (asLayer: boolean) => {
    let clip = own.current;
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find(value => value.startsWith('image/'));
        if (type) {
          clip = await recognize(await item.getType(type));
          break;
        }
      }
    } catch {
      /* Reading may be denied; fall back to the editor's own copy. */
    }
    if (clip) await pasteClip(clip, asLayer);
    else flash(t('Die Zwischenablage enthält kein Bild. Strg+V fügt Bilder aus anderen Programmen ein.'));
  };

  const pasteEvent = useEffectEvent((event: ClipboardEvent) => {
    const asLayer = asLayerNext.current;
    asLayerNext.current = false;
    if (blocked || !session.detail || isField(event.target)) return;
    const image = [...(event.clipboardData?.items ?? [])]
      .find(item => item.kind === 'file' && item.type.startsWith('image/'))
      ?.getAsFile();
    if (!image && !own.current) return;
    event.preventDefault();
    void (async () => {
      try {
        const clip = image ? await recognize(image) : own.current;
        if (clip) await pasteClip(clip, asLayer);
      } catch (e) {
        setError((e as Error).message);
      }
    })();
  });
  useEffect(() => {
    window.document.addEventListener('paste', pasteEvent);
    return () => window.document.removeEventListener('paste', pasteEvent);
  }, []);

  return {
    copy,
    paste,
    /** The browser's paste event follows its key and carries the image, but not whether Shift was held. */
    expectPaste: (asLayer: boolean) => {
      asLayerNext.current = asLayer;
    },
  };
}
