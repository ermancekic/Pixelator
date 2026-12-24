import { useState } from 'react';
import type { Operation } from '../core/types';
import type { Activity } from '../hooks/useActivity';
import type { AssetSession } from '../hooks/useAssetSession';
import type { View } from '../hooks/useCanvasView';
import type { Dialogs as DialogState } from '../hooks/useDialogs';
import type { Drawing } from '../hooks/useDrawing';
import type { Frames } from '../hooks/useFrames';
import type { Library } from '../hooks/useLibrary';
import type { Mcp } from '../hooks/useMcp';
import { useT } from '../i18n';
import type { Settings } from '../settings';
import { AboutDialog } from './AboutDialog';
import { CanvasDialog } from './CanvasDialog';
import { CreateDialog, FIRST_CHOICES } from './CreateDialog';
import { DeleteDialog } from './DeleteDialog';
import type { DialogControl } from './Dialog';
import { ExportDialog } from './ExportDialog';
import { McpDialog } from './McpDialog';
import { ProjectsDialog } from './ProjectsDialog';
import { SettingsDialog } from './SettingsDialog';
import { ShortcutsDialog } from './ShortcutsDialog';
import { TagsDialog } from './TagsDialog';

/** The open dialog with what it changes. A dialog closes itself once its request has succeeded. */
export function Dialogs({
  dialogs,
  session,
  library,
  activity: { busy, loading },
  view,
  drawing,
  frames,
  mcp,
  settings,
  onSettings,
  error,
  onImportProject,
}: {
  dialogs: DialogState;
  session: AssetSession;
  library: Library;
  activity: Activity;
  view: View;
  drawing: Drawing;
  frames: Frames;
  mcp: Mcp;
  settings: Settings;
  onSettings: (settings: Settings) => void;
  error: string;
  onImportProject: () => void;
}) {
  const t = useT();
  const [choices, setChoices] = useState(FIRST_CHOICES);
  const { open } = dialogs;
  const control: DialogControl = dialogs;
  const { detail, document } = session;
  const { project } = library;
  const closeAfter = async (request: Promise<unknown>) => {
    if (await request) dialogs.close();
  };
  const resize = async (operation: Operation, label: string) => {
    view.fitNext(true);
    if (await session.apply([operation], label)) {
      drawing.setSelection(null);
      dialogs.close();
    } else view.fitNext(false);
  };
  const deleteProject = async () => {
    if (!(await library.deleteProject())) return;
    session.close();
    dialogs.close();
  };
  switch (open) {
    case 'shortcuts':
      return <ShortcutsDialog control={control} />;
    case 'about':
      return <AboutDialog control={control} />;
    case 'mcp':
      return <McpDialog control={control} mcp={mcp} />;
    case 'settings':
      return <SettingsDialog control={control} settings={settings} onChange={onSettings} />;
    case 'export':
      return (
        detail && (
          <ExportDialog
            control={control}
            detail={detail}
            frameId={frames.frameId}
            revisions={session.revisions.length}
            initialFormat={dialogs.exportFormat}
          />
        )
      );
    case 'tags':
      return (
        detail &&
        document && (
          <TagsDialog
            control={control}
            doc={document}
            revisionId={detail.revision.id}
            frameIndex={frames.index}
            error={error}
            busy={busy}
            onSave={tags => void closeAfter(session.apply([{ op: 'set_tags', tags }], t('Tags geändert')))}
          />
        )
      );
    case 'canvas':
      return (
        detail && (
          <CanvasDialog
            control={control}
            doc={detail.revision.document}
            selection={drawing.selection?.rect ?? null}
            content={detail.revision.validation.boundingBox}
            error={error}
            busy={busy}
            onApply={(operation, label) => void resize(operation, label)}
          />
        )
      );
    case 'projects':
      return (
        <ProjectsDialog
          control={control}
          projects={library.projects}
          currentId={library.projectId}
          busy={busy}
          onSelect={id => {
            library.selectProject(id);
            dialogs.close();
          }}
          onCreate={() => dialogs.show('project')}
          onImport={() => {
            dialogs.close();
            onImportProject();
          }}
        />
      );
    case 'delete-project':
      return (
        <DeleteDialog
          control={control}
          what="project"
          name={project?.name ?? ''}
          error={error}
          busy={busy}
          ready={!!project && !busy && !loading}
          onDelete={() => void deleteProject()}
        />
      );
    case 'delete-asset':
      return (
        <DeleteDialog
          control={control}
          what="asset"
          name={detail?.asset.name ?? ''}
          error={error}
          busy={busy}
          ready={!!detail && !busy && !loading}
          onDelete={() => void closeAfter(session.deleteAsset())}
        />
      );
    case 'project':
    case 'asset':
    case 'variant':
      return (
        <CreateDialog
          key={open}
          control={control}
          kind={open}
          suggestedName={open === 'variant' ? t('{name} · Variante', { name: detail?.asset.name ?? 'Asset' }) : ''}
          suggestedSize={{ width: project?.style.width ?? 32, height: project?.style.height ?? 32 }}
          choices={choices}
          onChoose={setChoices}
          error={error}
          busy={busy}
          onCreateProject={(name, preset) => void closeAfter(library.createProject(name, preset))}
          onCreateAsset={asset => void closeAfter(session.createAsset(asset))}
          onCreateVariant={name => void closeAfter(session.createVariant(name))}
        />
      );
    case null:
      return null;
  }
}
