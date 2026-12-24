import { useEffect, useEffectEvent } from 'react';
import { isField, resolveShortcut } from '../view-helpers';
import type { Command, Tool } from '../view-helpers';
import type { AssetSession } from './useAssetSession';
import type { View } from './useCanvasView';
import type { Clipboard } from './useClipboard';
import type { Drawing } from './useDrawing';
import type { Tools } from './useToolOptions';

export type Commands = Record<Command, () => void>;

const isCommand = (action: Command | Tool, commands: Commands): action is Command => action in commands;

/** The keyboard: tools, commands, and the keys that end or complete what the pointer began. */
export function useShortcuts({
  commands,
  blocked,
  session,
  view,
  drawing,
  tools,
  clipboard,
}: {
  commands: Commands;
  /** Whether a dialog is open; it has its own keys. */
  blocked: boolean;
  session: AssetSession;
  view: View;
  drawing: Drawing;
  tools: Tools;
  clipboard: Clipboard;
}) {
  const keydown = useEffectEvent((event: KeyboardEvent) => {
    const action = resolveShortcut(event, isField(event.target) || blocked);
    switch (action) {
      case null:
        return;
      case 'pan-start':
        if (!session.document) return;
        // Space still presses a focused button.
        if (!(event.target instanceof HTMLElement && event.target.closest('button, a, summary, [role="button"]')))
          event.preventDefault();
        view.holdSpace(true);
        return;
      case 'cancel':
        event.preventDefault();
        view.interrupt();
        drawing.setSelection(null);
        session.leavePast();
        return;
      case 'paste':
      case 'paste-layer':
        clipboard.expectPaste(action === 'paste-layer');
        return;
      case 'commit':
        if (!drawing.drawingPolygon()) return;
        event.preventDefault();
        drawing.commitPolygon();
        return;
    }
    // Selected page text keeps the browser's own copy.
    if ((action === 'copy' || action === 'copy-merged' || action === 'cut') && window.getSelection()?.toString())
      return;
    if (view.dragging()) return;
    event.preventDefault();
    if (isCommand(action, commands)) commands[action]();
    else tools.set({ tool: action });
  });
  const keyup = useEffectEvent((event: KeyboardEvent) => {
    if (event.code === 'Space' || event.key === ' ') view.holdSpace(false);
  });
  useEffect(() => {
    window.addEventListener('keydown', keydown);
    window.addEventListener('keyup', keyup);
    return () => {
      window.removeEventListener('keydown', keydown);
      window.removeEventListener('keyup', keyup);
    };
  }, []);
}
