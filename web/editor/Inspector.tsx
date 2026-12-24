import { useState } from 'react';
import { AssetPreview } from '../AssetPreview';
import type { ExportFormat } from '../core/export-plan';
import type { Activity } from '../hooks/useActivity';
import type { AssetSession } from '../hooks/useAssetSession';
import type { Drawing } from '../hooks/useDrawing';
import type { Frames } from '../hooks/useFrames';
import type { Layers } from '../hooks/useLayers';
import type { Library } from '../hooks/useLibrary';
import type { PaletteEditor } from '../hooks/usePalette';
import type { Pixels } from '../hooks/usePixels';
import type { Tools } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { ReferencePanel } from '../ReferenceImage';
import type { useReferenceImage } from '../ReferenceImage';
import { ResizablePanel } from '../ResizablePanel';
import { TilePanel } from '../TilePanel';
import type { TemplateHint } from '../TilePanel';
import { AssetDetails } from './AssetDetails';
import { HistoryPanel } from './HistoryPanel';
import { LayersPanel } from './LayersPanel';
import { PalettePanel } from './PalettePanel';
import { ProjectStylePanel } from './ProjectStylePanel';

/** Everything about the open asset beside the canvas. It stays mounted while hidden, so it opens on the same tab again. */
export function Inspector({
  visible,
  session,
  library,
  activity: { busy, loading },
  frames: { frameId, playingId },
  layers,
  pixels,
  palette,
  tools,
  drawing,
  reference,
  onHint,
  onLoadPalette,
  onViewRevision,
  onResize,
  onExport,
  onError,
}: {
  visible: boolean;
  session: AssetSession;
  library: Library;
  activity: Activity;
  frames: Frames;
  layers: Layers;
  pixels: Pixels;
  palette: PaletteEditor;
  tools: Tools;
  drawing: Drawing;
  reference: ReturnType<typeof useReferenceImage>;
  onHint: (hint: TemplateHint | null) => void;
  onLoadPalette: () => void;
  onViewRevision: (revisionId: string) => void;
  onResize: () => void;
  onExport: (format?: ExportFormat) => void;
  onError: (message: string) => void;
}) {
  const t = useT();
  const [tab, setTab] = useState<'layers' | 'history'>('layers');
  if (!visible) return null;
  const { document, detail, editable } = session;
  const { project } = library;
  return (
    <ResizablePanel
      as="aside"
      id="inspector"
      label={t('Eigenschaften')}
      className="inspector"
      edge="left"
      minSize={230}
      flexiblePanel=".editor"
    >
      <AssetPreview doc={document} frameId={frameId} playing={!!playingId} />
      <PalettePanel
        document={document}
        palette={palette}
        tools={tools}
        onLoadFile={onLoadPalette}
        onExport={detail ? () => onExport('palette') : undefined}
      />
      <ResizablePanel
        id="layers"
        label={t('Ebenen und Verlauf')}
        className="inspector-section tabs-section"
        edge="bottom"
        minSize={185}
      >
        <div className="inspector-tabs">
          <button className={tab === 'layers' ? 'selected' : ''} onClick={() => setTab('layers')}>
            <Icon name="layers" size={14} /> {t('Ebenen')}
          </button>
          <button className={tab === 'history' ? 'selected' : ''} onClick={() => setTab('history')}>
            <Icon name="history" size={14} /> {t('Verlauf')}
          </button>
          {tab === 'layers' && (
            <IconButton
              icon="plus"
              label={t('Ebene hinzufügen')}
              disabled={!layers.canAdd}
              onClick={() => void layers.add()}
            />
          )}
        </div>
        {tab === 'layers' ? (
          <LayersPanel session={session} layers={layers} pixels={pixels} frameId={frameId} color={tools.color} />
        ) : (
          <HistoryPanel session={session} occupied={busy || loading} onView={onViewRevision} />
        )}
      </ResizablePanel>
      {detail && document && (
        <TilePanel
          key={detail.asset.id}
          assetId={detail.asset.id}
          doc={document}
          frameId={frameId}
          layerId={session.layerId}
          editable={editable}
          canDraw={session.canDraw}
          tile={drawing.tile}
          onApply={session.apply}
          onHint={onHint}
          onSelectTile={drawing.selectTile}
          onExport={() => onExport('tileset')}
        />
      )}
      {detail && document && (
        <AssetDetails
          detail={detail}
          document={document}
          validation={session.validation}
          editable={editable}
          apply={session.apply}
          onResize={onResize}
          onExport={() => onExport()}
        />
      )}
      {detail && (
        <ReferencePanel
          reference={reference.reference}
          disabled={!detail}
          onLoad={file => void reference.load(file).catch(e => onError((e as Error).message))}
          onChange={reference.update}
          onRemove={reference.remove}
        />
      )}
      {project && (
        <ProjectStylePanel
          project={project}
          presets={library.presets}
          busy={busy}
          onChange={style => void library.updateStyle(style)}
        />
      )}
    </ResizablePanel>
  );
}
