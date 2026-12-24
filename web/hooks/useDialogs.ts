import { useRef, useState } from 'react';
import type { ExportFormat } from '../core/export-plan';
import type { Activity } from './useActivity';
import type { DocumentListener } from './useAssetSession';
import { useLiveState } from './useLiveState';
import type { Messages } from './useMessages';

export type DialogKind =
  | 'projects'
  | 'project'
  | 'asset'
  | 'variant'
  | 'delete-asset'
  | 'delete-project'
  | 'shortcuts'
  | 'mcp'
  | 'tags'
  | 'canvas'
  | 'export'
  | 'settings'
  | 'about';
/** Dialogs that only show or change interface state, so they stay available while a request runs. */
const PASSIVE: DialogKind[] = ['shortcuts', 'mcp', 'projects', 'settings', 'about'];
/** Dialogs that show the error of their own request and so start without an older one. */
const FRESH: DialogKind[] = ['project', 'asset', 'variant', 'canvas'];
/** Dialogs that make no sense any more once the asset is closed. */
const ABOUT_THE_ASSET: DialogKind[] = ['delete-asset', 'delete-project', 'tags', 'canvas', 'export'];

export type Dialogs = ReturnType<typeof useDialogs>;

/** Which dialog is open, whether it may close, and where the focus goes afterwards. */
export function useDialogs(
  { busy, isOccupied }: Activity,
  { setError }: Messages,
  /** Where the focus goes when its former place is gone. */
  stage: () => HTMLElement | null,
) {
  const [open, setOpen, openNow] = useLiveState<DialogKind | null>(null);
  const [exportFormat, setExportFormat] = useState<ExportFormat | undefined>();
  /** What had the focus before the first dialog opened; one dialog may lead to the next. */
  const opener = useRef<HTMLElement | null>(null);

  const show = (kind: DialogKind) => {
    if (FRESH.includes(kind)) setError('');
    if (!PASSIVE.includes(kind) && isOccupied()) return;
    if (!openNow.current) {
      const { activeElement, body, documentElement } = window.document;
      const focused =
        activeElement instanceof HTMLElement && activeElement !== body && activeElement !== documentElement;
      opener.current = focused ? activeElement : stage();
    }
    setOpen(kind);
  };
  const documentChanged: DocumentListener = change => {
    const kind = openNow.current;
    if (!kind) return;
    // The delete dialog names the asset, so a new name needs a new decision.
    if (change === 'renamed' ? kind === 'delete-asset' : change === 'closed' && ABOUT_THE_ASSET.includes(kind))
      setOpen(null);
  };
  return {
    open,
    show,
    showExport: (format?: ExportFormat) => {
      setExportFormat(format);
      show('export');
    },
    exportFormat,
    close: () => setOpen(null),
    /** Whether the open dialog has to stay until its request is done. */
    locked: busy && !!open && !PASSIVE.includes(open),
    returnFocus: () => {
      if (openNow.current) return;
      const target = opener.current?.isConnected ? opener.current : stage();
      target?.focus({ preventScroll: true });
      opener.current = null;
    },
    documentChanged,
  };
}
