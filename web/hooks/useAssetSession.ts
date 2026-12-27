import { useEffect, useRef, useState } from 'react';
import { stripFrames } from '../animation-helpers';
import { api, newId } from '../api';
import { previewOperations } from '../core/engine';
import type {
  ApplyResult,
  Asset,
  AssetDetail,
  AssetType,
  EditScope,
  ImportedAsset,
  Operation,
  PixelDocument,
  Revision,
  RevisionSummary,
} from '../core/types';
import { serverMessage, t } from '../i18n';
import { createSaveQueue } from '../save-queue';
import { NO_STEPS, stepsAfter } from '../undo-steps';
import type { Activity } from './useActivity';
import type { Library } from './useLibrary';
import { useLiveState } from './useLiveState';
import type { Messages } from './useMessages';

/**
 * What happened to the asset on screen:
 * - opening: another asset is loading; the current one stays until it arrives
 * - opened: a chosen, created or imported asset is on screen
 * - saved: the same asset after an edit, or after an edit that failed
 * - replaced: other content of the same asset, after undo, redo, a restored version or a change from outside
 * - viewed: a past version is on screen, or the current one again
 * - renamed: only the name changed, from outside
 * - closed: no asset is open
 */
export type DocumentChange = 'opening' | 'opened' | 'saved' | 'replaced' | 'viewed' | 'renamed' | 'closed';
export type DocumentListener = (change: DocumentChange, document?: PixelDocument) => void;
/** Operations that become one version. */
interface Edit {
  operations: Operation[];
  label: string;
  editScope?: EditScope;
}
export interface NewAsset {
  name: string;
  type: AssetType;
  width: number;
  height: number;
  tileWidth?: number;
  tileHeight?: number;
}

/** An edit scope that allows everything the editor itself may change. */
export const fullScope = (doc: PixelDocument): EditScope => ({
  layerIds: doc.layers.map(layer => layer.id),
  allowLayerChanges: true,
  allowPaletteChanges: true,
  allowFrameChanges: true,
});

const readBase64 = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(',')[1]);
    reader.onerror = () => reject(new Error(t('Die Datei konnte nicht gelesen werden.')));
    reader.readAsDataURL(file);
  });

export type AssetSession = ReturnType<typeof useAssetSession>;

/** The open asset: its document on screen, its active layer and versions, and every change the service saves for it. */
export function useAssetSession(
  library: Library,
  activity: Activity,
  { setError, flash }: Messages,
  changed: DocumentListener,
) {
  const { projectId, assets, loadAssets } = library;
  const { busy, loading, setLoading, run, isBusy, isOccupied } = activity;
  const [detail, setDetail, detailNow] = useLiveState<AssetDetail | null>(null);
  const [preview, setPreview] = useState<PixelDocument | null>(null);
  /** The saved document with every stroke the service does not have yet, or null when it has them all. */
  const [unsaved, setUnsaved, unsavedNow] = useLiveState<PixelDocument | null>(null);
  const [strokes] = useState(createSaveQueue<Edit>);
  const [viewRevision, setViewRevision] = useState<Revision | null>(null);
  const [revisions, setRevisions] = useState<RevisionSummary[]>([]);
  const [steps, setSteps] = useState(NO_STEPS);
  const [layerId, setLayerId] = useState('');
  /** Counts what is on screen; an answer that finds another number than its request did comes too late. */
  const visit = useRef(0);
  const historyRequest = useRef(0);
  const historyLoading = useRef(false);
  const openingId = useRef('');
  const autoOpened = useRef('');

  const base = unsaved ?? detail?.revision.document;
  const document = preview ?? viewRevision?.document ?? base;
  const activeLayer = document?.layers.find(layer => layer.id === layerId);
  const viewingPast = !!viewRevision && viewRevision.id !== detail?.asset.headRevisionId;
  const editable = !!detail && !busy && !loading && !viewingPast;
  const layerOpen = !!activeLayer && activeLayer.visible && !activeLayer.locked;

  const install = (next: AssetDetail, change: 'opened' | 'saved' | 'replaced') => {
    const { layers } = next.revision.document;
    changed(change, next.revision.document);
    setDetail(next);
    setPreview(null);
    setUnsaved(null);
    setViewRevision(null);
    setLayerId(previous =>
      change !== 'opened' && layers.some(layer => layer.id === previous) ? previous : (layers.at(-1)?.id ?? ''),
    );
    if (change === 'opened') setRevisions([]);
    if (change !== 'saved') setSteps(NO_STEPS);
  };
  const close = () => {
    changed('closed');
    ++visit.current;
    ++historyRequest.current;
    historyLoading.current = false;
    openingId.current = '';
    strokes.clear();
    setDetail(null);
    setPreview(null);
    setUnsaved(null);
    setViewRevision(null);
    setRevisions([]);
    setSteps(NO_STEPS);
    setLayerId('');
    setLoading(false);
  };
  const loadHistory = async (id: string) => {
    const serial = ++historyRequest.current;
    const current = visit.current;
    historyLoading.current = true;
    const relevant = () =>
      serial === historyRequest.current && current === visit.current && id === detailNow.current?.asset.id;
    try {
      const next = await api<RevisionSummary[]>(`/assets/${id}/revisions`);
      if (relevant()) setRevisions(next);
    } catch (e) {
      if (relevant()) setError((e as Error).message);
    } finally {
      if (serial === historyRequest.current) historyLoading.current = false;
    }
  };
  /** Puts a version this window just made on top of the list. While the list still loads, it is asked for again. */
  const addToHistory = ({ id, assetId, parentId, label, actor, createdAt }: Revision) => {
    if (historyLoading.current) void loadHistory(assetId);
    else setRevisions(list => [{ id, assetId, parentId, label, actor, createdAt }, ...list]);
  };

  /** Loads what the user wants to see next. The next load or closing the asset makes its answer irrelevant. */
  const load = async (work: (relevant: () => boolean) => Promise<void>) => {
    const serial = ++visit.current;
    const relevant = () => serial === visit.current;
    setLoading(true);
    setError('');
    try {
      await work(relevant);
    } catch (e) {
      if (relevant()) setError((e as Error).message);
    } finally {
      if (relevant()) {
        openingId.current = '';
        setLoading(false);
      }
    }
  };
  const open = async (id: string) => {
    if (isBusy()) return;
    changed('opening');
    openingId.current = id;
    setRevisions([]);
    setViewRevision(null);
    setSteps(NO_STEPS);
    await load(async relevant => {
      const next = await api<AssetDetail>(`/assets/${id}`);
      if (!relevant() || !library.isCurrentProject(next.asset.projectId)) return;
      install(next, 'opened');
      await loadHistory(id);
    });
  };
  const openRevision = async (revisionId: string) => {
    const current = detailNow.current;
    if (!current || isOccupied()) return;
    if (revisionId === current.asset.headRevisionId) {
      setViewRevision(null);
      changed('viewed');
      return;
    }
    await load(async relevant => {
      const revision = await api<Revision>(`/assets/${current.asset.id}/revisions/${revisionId}`);
      if (!relevant() || current.asset.id !== detailNow.current?.asset.id) return;
      setViewRevision(revision);
      changed('viewed');
    });
  };

  // Another project closes the asset; the first asset of its list then opens by itself, once.
  useEffect(() => {
    autoOpened.current = '';
    close();
  }, [projectId]);
  useEffect(() => {
    const first = assets[0];
    if (detail || loading || busy || first?.projectId !== projectId || autoOpened.current === first.id) return;
    autoOpened.current = first.id;
    void open(first.id);
  }, [assets, projectId, detail, loading, busy]);

  /** Shows why a change failed. If somebody else changed the asset meanwhile, also their version and the advice. */
  const recover = async (error: unknown, visited: number, { id, headRevisionId }: Asset, advice: string) => {
    const relevant = () => visited === visit.current;
    if (!relevant()) return;
    setError((error as Error).message);
    try {
      const current = await api<AssetDetail>(`/assets/${id}`);
      if (!relevant() || current.asset.headRevisionId === headRevisionId) return;
      install(current, 'saved');
      setSteps(NO_STEPS);
      setError(advice);
      void loadHistory(id);
    } catch {
      /* Without the service the saved version stays on screen. */
    }
  };
  /** Saves an edit of the given version and has `show` put the answer on screen. Undefined when nothing was saved. */
  const send = async (
    { asset, revision }: AssetDetail,
    { operations, label, editScope }: Edit,
    show: (result: ApplyResult) => void,
  ) => {
    const visited = visit.current;
    try {
      const result = await api<ApplyResult>(`/assets/${asset.id}/operations`, {
        expectedRevision: asset.headRevisionId,
        requestId: newId(),
        actor: 'human',
        label,
        editScope: editScope ?? fullScope(revision.document),
        operations,
      });
      if (visited !== visit.current) return;
      setSteps(current => stepsAfter(current, asset.headRevisionId, 'edit'));
      show(result);
      addToHistory(result.revision);
      void loadAssets();
      return result;
    } catch (e) {
      if (visited === visit.current) {
        // Everything drawn since builds on the edit that was lost.
        strokes.clear();
        changed('saved');
        setPreview(null);
        setUnsaved(null);
      }
      await recover(
        e,
        visited,
        asset,
        t(
          'Das Asset wurde während der Anfrage geändert. Der aktuelle Stand ist geladen. Prüfe deine letzten Zeichenstriche, bevor du sie wiederholst.',
        ),
      );
    }
  };
  /** Saves operations as the next version. The answer is undefined when nothing was saved. */
  const apply = async (operations: Operation[], label: string, editScope?: EditScope) => {
    if (!detail || isOccupied() || viewingPast || !operations.length) return;
    return run(() => send(detail, { operations, label, editScope }, result => install(result, 'saved')));
  };
  /** Shows a stroke at once and saves it as the next version, after the strokes that are still being saved. */
  const saveStroke = (operations: Operation[], label: string, editScope: EditScope) => {
    const before = unsavedNow.current ?? detailNow.current?.revision.document;
    setPreview(null);
    if (!before || viewingPast || !operations.length || (isOccupied() && !strokes.running())) return;
    try {
      setUnsaved(previewOperations(before, operations, editScope));
    } catch (e) {
      setError((e as Error).message);
      return;
    }
    strokes.add({ operations, label, editScope });
    if (strokes.running()) return;
    void run(() =>
      strokes.drain(async edit => {
        const result = await send(detailNow.current!, edit, saved => {
          setDetail(saved);
          // The next stroke may have begun, so only the document below it changes hands.
          if (strokes.empty()) setUnsaved(null);
        });
        return !!result;
      }),
    );
  };
  const restore = async (revisionId: string, direction?: 'undo' | 'redo') => {
    if (!detail || isOccupied()) return;
    const { asset } = detail;
    const visited = visit.current;
    await run(
      async () => {
        try {
          const next = await api<AssetDetail>(`/assets/${asset.id}/restore`, {
            revisionId,
            expectedRevision: asset.headRevisionId,
            requestId: newId(),
            label:
              direction === 'undo'
                ? t('Rückgängig')
                : direction === 'redo'
                  ? t('Wiederholen')
                  : t('Version wiederhergestellt'),
          });
          if (visited !== visit.current) return;
          install(next, 'replaced');
          setSteps(stepsAfter(steps, asset.headRevisionId, direction ?? 'edit'));
          void loadAssets();
          addToHistory(next.revision);
        } catch (e) {
          await recover(
            e,
            visited,
            asset,
            t(
              'Das Asset wurde während der Anfrage geändert. Der aktuelle Stand ist geladen. Prüfe diese Version vor einer erneuten Wiederherstellung.',
            ),
          );
        }
      },
      { keepError: true },
    );
  };

  /** Asks the service for a new asset and opens it; the answer unless the user has left the project meanwhile. */
  const add = async <T extends AssetDetail>(path: string, body: object): Promise<T | false> => {
    const visited = visit.current;
    const next = await api<T>(path, body);
    if (visited !== visit.current || !library.isCurrentProject(next.asset.projectId)) return false;
    install(next, 'opened');
    void loadAssets();
    addToHistory(next.revision);
    return next;
  };
  const createAsset = async (asset: NewAsset) => {
    if (isOccupied()) return;
    return run(() => add('/assets', { projectId, ...asset }));
  };
  const createVariant = async (name: string) => {
    if (!detail || isOccupied()) return;
    return run(() => add(`/assets/${detail.asset.id}/variant`, { name }));
  };
  /** Opens a PNG or an Aseprite file as a new asset. */
  const importImage = async (file: File) => {
    if (!projectId || isOccupied()) return;
    await run(async () => {
      if (/\.(aseprite|ase)$/i.test(file.name)) {
        const name = file.name.replace(/\.\w+$/, '');
        const asepriteBase64 = await readBase64(file);
        const next = await add<ImportedAsset>('/import', { projectId, name, type: 'prop', asepriteBase64 });
        if (!next) return;
        flash(t('Aseprite-Datei importiert'));
        if (next.notes?.length)
          window.alert([t('Nicht alles ließ sich übernehmen:'), ...next.notes.map(serverMessage)].join('\n\n'));
        return;
      }
      const pngBase64 = await readBase64(file);
      const name = file.name.replace(/\.png$/i, '');
      const strip = stripFrames(pngBase64);
      const animated =
        strip &&
        window.confirm(
          t(
            '„{name}“ als Animation mit {count} Frames à {size} × {size} px importieren? Abbrechen importiert ein Einzelbild.',
            { name, count: strip.frameCount, size: strip.frameWidth },
          ),
        );
      if (await add('/import', { projectId, name, type: 'prop', pngBase64, ...(animated ? strip : {}) }))
        flash(t('PNG verlustfrei importiert'));
    });
  };
  const deleteAsset = async () => {
    const asset = detailNow.current?.asset;
    if (!asset || isOccupied()) return;
    return run(async () => {
      await api(`/assets/${asset.id}?expectedName=${encodeURIComponent(asset.name)}`, undefined, 'DELETE');
      if (detailNow.current?.asset.id === asset.id) close();
      library.forgetAsset(asset.id);
      flash(t('Asset gelöscht'));
      return true;
    });
  };

  /**
   * Shows what changed outside the editor. False when the answer came while the user was drawing or saving: then it is
   * dropped, and the caller asks again later.
   */
  const refresh = async (drawing: () => boolean): Promise<boolean> => {
    const before = detailNow.current;
    if (!before) return true;
    const visited = visit.current;
    const relevant = () => visited === visit.current && before.asset.id === detailNow.current?.asset.id;
    try {
      const next = await api<AssetDetail>(`/assets/${before.asset.id}`);
      if (!relevant()) return true;
      if (isOccupied() || drawing() || before.asset.headRevisionId !== detailNow.current?.asset.headRevisionId)
        return false;
      if (before.asset.name !== next.asset.name) changed('renamed');
      if (next.asset.headRevisionId === before.asset.headRevisionId) {
        // A new name or tag leaves the canvas, selection and undo history alone.
        setDetail({ ...before, asset: next.asset });
        return true;
      }
      install(next, 'replaced');
      flash(t('Asset extern aktualisiert'));
      void loadHistory(next.asset.id);
    } catch (e) {
      if ((e as { status?: number }).status === 404 && relevant()) {
        close();
        void loadAssets();
      }
    }
    return true;
  };

  return {
    detail,
    /** The document on screen: an unsaved preview, a past version or the current one. */
    document,
    preview,
    setPreview,
    validation: viewRevision?.validation ?? detail?.revision.validation,
    revisions,
    viewRevision,
    viewingPast,
    leavePast: () => setViewRevision(null),
    layerId,
    setLayerId,
    activeLayer,
    editable,
    canDraw: editable && layerOpen,
    /** What the next stroke is drawn on: the saved document with the strokes still on their way. */
    base,
    /** Whether the pointer may draw. Unlike other changes, a stroke need not wait until the last one is saved. */
    drawable: !!detail && !loading && !viewingPast && (!busy || strokes.running()),
    /** Whether the active layer takes pixels. */
    layerOpen,
    saveStroke,
    canUndo: steps.undo.length > 0 && !busy && !loading && !viewingPast,
    canRedo: steps.redo.length > 0 && !busy && !loading && !viewingPast,
    undo: () => {
      const id = steps.undo.at(-1);
      if (id && !viewingPast) void restore(id, 'undo');
    },
    redo: () => {
      const id = steps.redo.at(-1);
      if (id && !viewingPast) void restore(id, 'redo');
    },
    restore,
    open,
    openRevision,
    apply,
    createAsset,
    createVariant,
    importImage,
    deleteAsset,
    refresh,
    close,
    /** The open asset right now, for code that goes on after a request. */
    current: () => detailNow.current,
    openingId: () => openingId.current,
  };
}
