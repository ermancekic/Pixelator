import type { Mcp } from '../hooks/useMcp';
import { useT } from '../i18n';
import { Icon, IconButton } from '../icons';
import { MenuBar } from '../MenuBar';
import type { Menu } from '../MenuBar';
import { Brand } from './Brand';

export function Topbar({
  menus,
  mcp,
  mcpOpen,
  onToggleLibrary,
  onOpenMcp,
  onOpenSettings,
}: {
  menus: Menu[];
  mcp: Mcp;
  mcpOpen: boolean;
  onToggleLibrary: () => void;
  onOpenMcp: () => void;
  onOpenSettings: () => void;
}) {
  const t = useT();
  return (
    <header className="topbar">
      <button className="brand" onClick={onToggleLibrary} title={t('Bibliothek ein-/ausblenden')}>
        <Brand />
      </button>
      <MenuBar menus={menus} label={t('Anwendungsmenü')} />
      <div className="top-actions">
        <button
          className={`connection mcp-trigger${mcp.online ? '' : ' offline'}${mcp.pulse ? ' busy' : ''}`}
          onClick={onOpenMcp}
          aria-haspopup="dialog"
          aria-expanded={mcpOpen}
          aria-label={t('MCP-Server öffnen')}
          title={t('MCP-Server verwalten')}
        >
          <Icon name="server" size={15} />
          <span>MCP</span>
          <i />
          <span>{mcp.label}</span>
          <Icon name="arrow" size={13} />
        </button>
        <IconButton icon="settings" label={t('Einstellungen (Strg+,)')} onClick={onOpenSettings} />
      </div>
    </header>
  );
}
