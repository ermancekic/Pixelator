import { useEffect, useRef, useState } from 'react';

/**
 * True while an agent's MCP request runs and for a moment after each one, so even a call of a few milliseconds shows
 * as a pulse of the status mark. The same file lives in Modelator, Pixelator and Sonator.
 */
export function useAgentPulse(status: { requests: number; activeRequests?: number } | null, holdMs = 1600): boolean {
  const [pulse, setPulse] = useState(false);
  const lastRequests = useRef<number | null>(null);
  const wasActive = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!status) return;
    const active = (status.activeRequests ?? 0) > 0;
    const arrived = lastRequests.current !== null && status.requests > lastRequests.current;
    const ended = wasActive.current && !active;
    lastRequests.current = status.requests;
    wasActive.current = active;
    if (!active && !arrived && !ended) return;
    window.clearTimeout(timer.current);
    setPulse(true);
    if (!active) timer.current = window.setTimeout(() => setPulse(false), holdMs);
  }, [status, holdMs]);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return pulse;
}
