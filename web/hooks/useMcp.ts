import { useState } from 'react';
import { useAgentPulse } from '../agent-pulse';
import { api } from '../api';
import type { McpStatus } from '../core/types';
import { t } from '../i18n';

export type Mcp = ReturnType<typeof useMcp>;

/** The MCP server agents draw through, as far as the event stream tells, and its start and stop buttons. */
export function useMcp() {
  /** Whether the editor hears the service. Without it the last status says nothing. */
  const [connected, setConnected] = useState(false);
  const [status, setStatus] = useState<McpStatus | null>(null);
  const [switching, setSwitching] = useState(false);
  const [error, setError] = useState('');
  const pulse = useAgentPulse(status);
  const control = async (action: 'start' | 'stop') => {
    if (switching || !connected) return;
    setSwitching(true);
    setError('');
    try {
      await api<McpStatus>(`/mcp/${action}`, undefined, 'POST');
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSwitching(false);
    }
  };
  const online = connected && !!status?.running;
  return {
    connected,
    setConnected,
    status,
    setStatus,
    online,
    /** Whether an agent is calling right now. */
    pulse: online && pulse,
    label: !connected
      ? t('Nicht verbunden')
      : !status
        ? t('Status wird geladen')
        : !status.running
          ? t('Gestoppt')
          : status.activeRequests
            ? t('Aktiv')
            : t('Bereit'),
    switching,
    error,
    control,
  };
}
