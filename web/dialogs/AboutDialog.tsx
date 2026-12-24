import { Brand } from '../editor/Brand';
import { useT } from '../i18n';
import { Dialog, DialogHeading } from './Dialog';
import type { DialogControl } from './Dialog';

export function AboutDialog({ control }: { control: DialogControl }) {
  const t = useT();
  return (
    <Dialog name="about" className="about-modal" control={control}>
      <DialogHeading closeLabel={t('Info schließen')} autoFocus>
        <span className="brand about-brand">
          <Brand titleId="about-title" />
        </span>
      </DialogHeading>
      <p>
        {t(
          'Lokales Pixel-Art-Studio für Menschen und KI-Agenten: zeichnen, animieren, Tilesets bauen und über MCP mit Claude, Codex oder Antigravity zusammenarbeiten.',
        )}
      </p>
      <p className="about-links">
        <a href="https://github.com/ermancekic/Pixelator" target="_blank" rel="noreferrer">
          {t('GitHub')}
        </a>
        <a href="https://github.com/ermancekic/Pixelator/tree/main/docs" target="_blank" rel="noreferrer">
          {t('Dokumentation')}
        </a>
      </p>
    </Dialog>
  );
}
