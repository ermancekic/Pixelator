import { useRef, useState } from 'react';
import { Dialogs } from './dialogs/Dialogs';
import { Alerts } from './editor/Alerts';
import { CanvasStage } from './editor/CanvasStage';
import { EditorHeading } from './editor/EditorHeading';
import { EmptyStage } from './editor/EmptyStage';
import { FileInput } from './editor/FileInput';
import { Inspector } from './editor/Inspector';
import { LibraryPanel } from './editor/Library';
import { editorMenus } from './editor/menus';
import { StatusBar } from './editor/StatusBar';
import { ToolBar } from './editor/ToolBar';
import { ToolRail } from './editor/ToolRail';
import { Topbar } from './editor/Topbar';
import { useActivity } from './hooks/useActivity';
import { useAssetSession } from './hooks/useAssetSession';
import { useCanvasView } from './hooks/useCanvasView';
import { useClipboard } from './hooks/useClipboard';
import { useDialogs } from './hooks/useDialogs';
import { useDrawing } from './hooks/useDrawing';
import { useFrames } from './hooks/useFrames';
import { useLayers } from './hooks/useLayers';
import { useLibrary } from './hooks/useLibrary';
import { useMcp } from './hooks/useMcp';
import { useMessages } from './hooks/useMessages';
import { usePalette } from './hooks/usePalette';
import { usePixels } from './hooks/usePixels';
import { useServerEvents } from './hooks/useServerEvents';
import { useSettings } from './hooks/useSettings';
import { useShortcuts } from './hooks/useShortcuts';
import type { Commands } from './hooks/useShortcuts';
import { useToolOptions } from './hooks/useToolOptions';
import { I18nContext, t } from './i18n';
import { useReferenceImage } from './ReferenceImage';
import type { TemplateHint } from './TilePanel';
import { Timeline } from './Timeline';

/** Connects the parts of the editor. Each hook owns one part of its state and the code that changes it. */
export default function App() {
  const { settings, setSettings, toggle } = useSettings();
  const messages = useMessages();
  const activity = useActivity(messages);
  const library = useLibrary(activity, messages);
  // The parts below reset themselves when the document changes, which only happens after all of them exist.
  const session = useAssetSession(library, activity, messages, (change, next) => {
    view.documentChanged(change);
    drawing.documentChanged(change);
    frames.documentChanged(change);
    tools.documentChanged(change, next);
    dialogs.documentChanged(change);
  });
  const { document, detail } = session;
  const tools = useToolOptions(document);
  const frames = useFrames(session);
  const { frameId } = frames;
  const dialogs = useDialogs(activity, messages, () => view.stage.current);
  const blocked = dialogs.open !== null;
  const view = useCanvasView({
    document,
    tool: tools.tool,
    blocked,
    loading: activity.loading,
    drawing: {
      stroking: () => drawing.stroking(),
      cancel: () => drawing.cancel(),
      leave: () => drawing.leave(),
    },
  });
  const drawing = useDrawing(session, frames, tools, view, messages);
  const layers = useLayers(session);
  const pixels = usePixels(session, drawing, frameId, tools.color, messages);
  const palette = usePalette(session, tools.color, messages);
  const clipboard = useClipboard(session, drawing, pixels, frameId, tools, messages, blocked);
  const reference = useReferenceImage(detail?.asset.id);
  const [hint, setHint] = useState<TemplateHint | null>(null);
  const mcp = useMcp();
  useServerEvents(library, session, activity, mcp, () => drawing.stroking() || drawing.drawingPolygon());

  const commands: Commands = {
    undo: () => !view.dragging() && session.undo(),
    redo: () => !view.dragging() && session.redo(),
    export: () => detail && dialogs.showExport(),
    settings: () => dialogs.show('settings'),
    help: () => dialogs.show('shortcuts'),
    grid: () => toggle('showGrid'),
    'toggle-library': () => toggle('showLibrary'),
    'toggle-timeline': () => toggle('showTimeline'),
    'zoom-in': () => view.zoomBy(1),
    'zoom-out': () => view.zoomBy(-1),
    fit: view.fit,
    'actual-size': view.actualSize,
    'previous-frame': () => frames.step(-1),
    'next-frame': () => frames.step(1),
    play: frames.togglePlay,
    onion: frames.toggleOnion,
    'select-all': drawing.selectAll,
    deselect: () => drawing.setSelection(null),
    delete: pixels.clearSelection,
    copy: () => void clipboard.copy(),
    'copy-merged': () => void clipboard.copy({ merged: true }),
    cut: () => void clipboard.copy({ cut: true }),
    'swap-colors': tools.swapColors,
    'brush-smaller': () => tools.resizeBrush(-1),
    'brush-larger': () => tools.resizeBrush(1),
  };
  useShortcuts({ commands, blocked, session, view, drawing, tools, clipboard });

  const imageInput = useRef<HTMLInputElement>(null);
  const projectInput = useRef<HTMLInputElement>(null);
  const paletteInput = useRef<HTMLInputElement>(null);
  const chooseImage = () => imageInput.current?.click();
  const chooseProject = () => projectInput.current?.click();
  const resizeCanvas = () => dialogs.show('canvas');
  const createFirst = () => dialogs.show(library.project ? 'asset' : 'project');
  const occupied = activity.busy || activity.loading;
  const menus = editorMenus({
    commands,
    session,
    activity,
    project: library.project,
    frames,
    layers,
    pixels,
    drawing,
    clipboard,
    zoom: view.zoom,
    settings,
    onToggle: toggle,
    onDialog: dialogs.show,
    onImportImage: chooseImage,
    onImportProject: chooseProject,
  });

  return (
    <I18nContext value={settings.language}>
      <div className="app-shell">
        <Topbar
          menus={menus}
          mcp={mcp}
          mcpOpen={dialogs.open === 'mcp'}
          onToggleLibrary={commands['toggle-library']}
          onOpenMcp={() => dialogs.show('mcp')}
          onOpenSettings={commands.settings}
        />
        <main className={`workspace${settings.showLibrary ? '' : ' library-collapsed'}`}>
          {settings.showLibrary && (
            <LibraryPanel
              library={library}
              activity={activity}
              openAssetId={detail?.asset.id}
              openDialog={dialogs.open}
              onOpen={id => void session.open(id)}
              onShowDialog={dialogs.show}
              onCreate={dialogs.show}
              onImportImage={chooseImage}
              onImportProject={chooseProject}
            />
          )}
          <section className="editor" aria-label={t('Pixeleditor')}>
            <EditorHeading
              session={session}
              occupied={occupied}
              onResize={resizeCanvas}
              onDelete={() => dialogs.show('delete-asset')}
              onVariant={() => dialogs.show('variant')}
              onExport={commands.export}
            />
            <ToolBar
              session={session}
              tools={tools}
              drawing={drawing}
              zoom={view.zoom}
              grid={settings.showGrid}
              commands={commands}
              onPaste={() => void clipboard.paste(false)}
            />
            <Alerts messages={messages} session={session} occupied={occupied} />
            <div className="editor-workspace">
              <ToolRail document={document} tools={tools} />
              <CanvasStage
                session={session}
                frames={frames}
                tools={tools}
                view={view}
                drawing={drawing}
                reference={reference.reference}
                hint={hint}
                grid={settings.showGrid}
                tileGrid={settings.showTileGrid}
                loading={activity.loading}
              >
                <EmptyStage hasProject={!!library.project} onCreate={createFirst} />
              </CanvasStage>
            </div>
            <StatusBar session={session} busy={activity.busy} cursor={drawing.cursor} />
            {settings.showTimeline && document && (
              <Timeline
                doc={document}
                frames={frames}
                editable={session.editable}
                onEditTags={() => dialogs.show('tags')}
              />
            )}
          </section>
          <Inspector
            visible={settings.showInspector}
            session={session}
            library={library}
            activity={activity}
            frames={frames}
            layers={layers}
            pixels={pixels}
            palette={palette}
            tools={tools}
            drawing={drawing}
            reference={reference}
            onHint={setHint}
            onLoadPalette={() => paletteInput.current?.click()}
            onViewRevision={id => !drawing.stroking() && void session.openRevision(id)}
            onResize={resizeCanvas}
            onExport={dialogs.showExport}
            onError={messages.setError}
          />
        </main>
        {messages.notice && (
          <div className="toast" role="status">
            {messages.notice}
          </div>
        )}
        <FileInput
          ref={imageInput}
          accept="image/png,.png,.aseprite,.ase"
          onFile={file => void session.importImage(file)}
        />
        <FileInput
          ref={projectInput}
          accept="application/json,.json"
          onFile={file => void library.importProject(file)}
        />
        <FileInput
          ref={paletteInput}
          accept=".gpl,.hex,.pal,.txt,text/plain"
          onFile={file => void palette.loadFile(file)}
        />
        <Dialogs
          dialogs={dialogs}
          session={session}
          library={library}
          activity={activity}
          view={view}
          drawing={drawing}
          frames={frames}
          mcp={mcp}
          settings={settings}
          onSettings={setSettings}
          error={messages.error}
          onImportProject={chooseProject}
        />
      </div>
    </I18nContext>
  );
}
