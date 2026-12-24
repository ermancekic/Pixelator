import { useEffect, useEffectEvent, useRef } from 'react';
import type { McpStatus } from '../core/types';
import { whileVisible } from '../while-visible';
import type { Activity } from './useActivity';
import type { AssetSession } from './useAssetSession';
import type { Library } from './useLibrary';
import type { Mcp } from './useMcp';

interface ServerEvent {
  type: string;
  assetId?: string;
  projectId?: string;
  status?: McpStatus;
}
/** How often a change that waits for a stroke or a save is tried again. */
const RETRY_MS = 500;

/** Follows the service: agents and other windows change projects and assets while the editor is open. */
export function useServerEvents(
  library: Library,
  session: AssetSession,
  { isOccupied }: Activity,
  mcp: Mcp,
  drawing: () => boolean,
) {
  /** Whether the open asset may be out of date. */
  const pending = useRef(false);
  const refreshing = useRef(false);

  const refresh = useEffectEvent(async () => {
    if (!pending.current || refreshing.current || !session.current() || isOccupied() || drawing()) return;
    pending.current = false;
    refreshing.current = true;
    if (!(await session.refresh(drawing))) pending.current = true;
    refreshing.current = false;
  });
  const connected = useEffectEvent(() => {
    mcp.setConnected(true);
    pending.current = true;
    void library.reloadProjects();
    void library.loadAssets();
    void refresh();
  });
  const receive = useEffectEvent(({ type, assetId, projectId, status }: ServerEvent) => {
    if (type === 'mcp') {
      if (status) mcp.setStatus(status);
      return;
    }
    if (type === 'project-deleted') {
      void library.reloadProjects();
      if (library.isCurrentProject(projectId)) {
        pending.current = false;
        library.clearAssets();
        session.close();
      }
      return;
    }
    const openId = session.current()?.asset.id;
    if (type === 'asset-deleted') {
      if (assetId === openId || assetId === session.openingId()) {
        pending.current = false;
        session.close();
      }
      if (assetId && library.isCurrentProject(projectId)) library.forgetAsset(assetId);
      return;
    }
    if (type === 'project') void library.reloadProjects();
    if (!projectId || library.isCurrentProject(projectId)) void library.loadAssets();
    if (assetId === openId) {
      pending.current = true;
      void refresh();
    }
  });

  useEffect(() => {
    // Browsers allow six connections per address, and a page keeps this one. So only pages in view have it; with more
    // tabs open, nothing would load any more. Whoever comes back into view connects again and catches up.
    const disconnect = whileVisible(() => {
      const events = new EventSource('/api/events');
      events.onopen = () => connected();
      events.onerror = () => mcp.setConnected(false);
      events.onmessage = event => {
        try {
          receive(JSON.parse(event.data) as ServerEvent);
        } catch {
          /* Ignore malformed events. */
        }
      };
      return () => events.close();
    });
    const retry = window.setInterval(() => void refresh(), RETRY_MS);
    return () => {
      window.clearInterval(retry);
      disconnect();
    };
  }, []);
}
