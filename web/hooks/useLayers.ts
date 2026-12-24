import { newId } from '../api';
import { MAX_LAYERS, MAX_NAME } from '../core/limits';
import type { PixelLayer } from '../core/types';
import { t } from '../i18n';
import type { AssetSession } from './useAssetSession';

/** Room for what the translations add to the name of a copied layer. */
const COPY_SUFFIX = 10;

export type Layers = ReturnType<typeof useLayers>;

/** The commands of the layer list and the layer menu; they act on the active layer. */
export function useLayers({ document, activeLayer, layerId, setLayerId, editable, apply }: AssetSession) {
  const layers = document?.layers ?? [];
  const below = activeLayer && layers[layers.indexOf(activeLayer) - 1];
  const visible = layers.filter(layer => layer.visible);
  const full = layers.length >= MAX_LAYERS;

  const add = async () => {
    if (!document || !editable || full) return;
    const id = newId();
    const name = t('Ebene {number}', { number: layers.length + 1 });
    if (await apply([{ op: 'add_layer', id, name }], t('Ebene hinzugefügt'))) setLayerId(id);
  };
  const duplicate = async () => {
    if (!activeLayer || !editable || full) return;
    const id = newId();
    const name = t('{name} Kopie', { name: activeLayer.name.slice(0, MAX_NAME - COPY_SUFFIX) });
    if (await apply([{ op: 'duplicate_layer', layerId, id, name }], t('Ebene dupliziert'))) setLayerId(id);
  };
  const mergeDown = async () => {
    if (!activeLayer || !below) return;
    if (await apply([{ op: 'merge_layers', layerIds: [below.id, activeLayer.id] }], t('Ebenen zusammengeführt')))
      setLayerId(below.id);
  };
  const flatten = async () => {
    if (visible.length < 2) return;
    const layerIds = visible.map(layer => layer.id);
    if (await apply([{ op: 'merge_layers', layerIds }], t('Sichtbare Ebenen zusammengeführt'))) setLayerId(layerIds[0]);
  };
  const remove = () => {
    if (!activeLayer || !editable || layers.length === 1 || activeLayer.locked) return;
    const { name } = activeLayer;
    if (window.confirm(t('Ebene „{name}“ löschen? Du kannst die Änderung rückgängig machen.', { name })))
      void apply([{ op: 'remove_layer', layerId }], t('Ebene gelöscht'));
  };
  /** Moves the active layer up (1) or down (-1) in the stack. */
  const move = (delta: 1 | -1) => {
    const layerIds = layers.map(layer => layer.id);
    const from = layerIds.indexOf(layerId);
    [layerIds[from], layerIds[from + delta]] = [layerIds[from + delta], layerIds[from]];
    void apply([{ op: 'reorder_layers', layerIds }], t('Ebene verschoben'));
  };
  const rename = (name: string) => {
    if (name.trim() && name !== activeLayer?.name)
      void apply([{ op: 'update_layer', layerId, name: name.trim() }], t('Ebene umbenannt'));
  };
  return {
    canAdd: editable && !full,
    canDuplicate: editable && !!activeLayer && !full,
    canMergeDown:
      editable && !!activeLayer && !!below && [activeLayer, below].every(layer => layer.visible && !layer.locked),
    canFlatten: editable && visible.length > 1 && visible.every(layer => !layer.locked),
    canRemove: editable && !!activeLayer && layers.length !== 1 && !activeLayer.locked,
    add,
    duplicate,
    mergeDown,
    flatten,
    remove,
    move,
    rename,
    toggleVisible: ({ id, visible: shown }: PixelLayer) =>
      void apply([{ op: 'update_layer', layerId: id, visible: !shown }], t('Ebenensichtbarkeit geändert')),
    toggleLocked: ({ id, locked }: PixelLayer) =>
      void apply([{ op: 'update_layer', layerId: id, locked: !locked }], t('Ebenensperre geändert')),
  };
}
