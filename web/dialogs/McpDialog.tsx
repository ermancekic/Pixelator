import { useEffect, useState } from 'react';
import type { McpAgent } from '../core/types';
import type { Mcp } from '../hooks/useMcp';
import { localeOf, useLanguage, useT } from '../i18n';
import { Icon } from '../icons';
import { Dialog, DialogHeading, FormError } from './Dialog';
import type { DialogControl } from './Dialog';

const AGENTS: Record<McpAgent, string> = { claude: 'Claude', codex: 'Codex', antigravity: 'Antigravity' };

/** The time since the start as h:mm:ss, counted here because the service only sends its start. */
function useUptime(startedAt: string | null | undefined) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const seconds = startedAt ? Math.max(0, Math.floor((now - Date.parse(startedAt)) / 1000)) : 0;
  const digits = (value: number) => String(value % 60).padStart(2, '0');
  return `${Math.floor(seconds / 3600)}:${digits(Math.floor(seconds / 60))}:${digits(seconds)}`;
}

/** State of the MCP server and of the agents that use it. */
export function McpDialog({ control, mcp }: { control: DialogControl; mcp: Mcp }) {
  const t = useT();
  const locale = localeOf(useLanguage());
  const { connected, status, online, switching } = mcp;
  const uptime = useUptime(status?.startedAt);
  return (
    <Dialog name="mcp" className="mcp-modal" backdropClassName="mcp-backdrop" control={control}>
      <DialogHeading className="mcp-heading" closeLabel={t('MCP-Fenster schließen')} autoFocus>
        <span className="document-icon">
          <Icon name="server" size={22} />
        </span>
        <div>
          <h2 id="mcp-title">{t('MCP-Server')}</h2>
          <p>{t('Deine Verbindung zum Pixel Artist')}</p>
        </div>
      </DialogHeading>
      <div className="mcp-connection">
        <span>{t('Serverstatus')}</span>
        <span className={`connection${online ? '' : ' offline'}`} role="status">
          <i />
          {mcp.label}
        </span>
      </div>
      <div className="mcp-connection">
        <span>{t('Editor-Verbindung')}</span>
        <span className={`connection${connected ? '' : ' offline'}`}>
          <i />
          {connected ? t('Verbunden') : t('Unterbrochen')}
        </span>
      </div>
      <section className="mcp-agents" aria-label={t('Agenten-Verbindungen')}>
        {(Object.keys(AGENTS) as McpAgent[]).map(id => {
          const agent = status?.agents?.[id];
          const live = online && agent?.connected;
          return (
            <div className="mcp-agent" key={id}>
              <div>
                <strong>{AGENTS[id]}</strong>
                <small>
                  {agent?.lastSeenAt
                    ? t('Letzter Kontakt: {time}', {
                        time: new Date(agent.lastSeenAt).toLocaleTimeString(locale),
                      })
                    : t('Noch kein Kontakt')}
                </small>
              </div>
              <span className={`connection${live ? '' : ' offline'}`} role="status">
                <i />
                {!connected || !agent ? t('Unbekannt') : live ? t('Verbunden') : t('Nicht verbunden')}
              </span>
            </div>
          );
        })}
      </section>
      <FormError message={mcp.error} />
      <div className="mcp-actions">
        <button
          className="button primary"
          disabled={!connected || !status || status.running || switching}
          onClick={() => void mcp.control('start')}
        >
          <Icon name="play" size={15} />
          Start
        </button>
        <button className="button mcp-stop" disabled={!online || switching} onClick={() => void mcp.control('stop')}>
          <Icon name="stop" size={14} />
          {t('Stopp')}
        </button>
        {switching && <span role="status">{t('Wird umgeschaltet …')}</span>}
      </div>
      <div className="mcp-stats">
        <div>
          <span>{t('Laufzeit')}</span>
          <strong>{online ? uptime : '—'}</strong>
        </div>
        <div>
          <span>{t('Aktive Anfragen')}</span>
          <strong>{connected ? (status?.activeRequests ?? '—') : '—'}</strong>
        </div>
        <div>
          <span>{t('Anfragen gesamt')}</span>
          <strong>{status?.requests ?? '—'}</strong>
        </div>
        <div>
          <span>{t('Tool-Anfragen')}</span>
          <strong>{status?.toolCalls ?? '—'}</strong>
        </div>
      </div>
      <label className="mcp-endpoint">
        {t('MCP-Endpunkt')}
        <input
          aria-label={t('MCP-Endpunkt')}
          readOnly
          value={status?.endpoint ?? ''}
          placeholder={t('Wird geladen …')}
        />
      </label>
      <p className="mcp-last-request">
        {t('Letzte Anfrage')}{' '}
        <span>{status?.lastRequestAt ? new Date(status.lastRequestAt).toLocaleString(locale) : t('Noch keine')}</span>
      </p>
      <p className="mcp-note">
        {t(
          'Stopp pausiert neue MCP-Anfragen. Laufende Anfragen werden abgeschlossen. Inaktive Sitzungen enden nach 5 Minuten ohne Kontakt. Zähler seit App-Start.',
        )}
      </p>
    </Dialog>
  );
}
