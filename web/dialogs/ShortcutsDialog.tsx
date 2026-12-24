import type { ReactNode } from 'react';
import { useT } from '../i18n';
import { TOOLS } from '../tools';
import { Dialog, DialogHeading } from './Dialog';
import type { DialogControl } from './Dialog';

export function ShortcutsDialog({ control }: { control: DialogControl }) {
  const t = useT();
  return (
    <Dialog name="shortcuts" className="shortcuts-modal" control={control}>
      <DialogHeading closeLabel={t('Tastenkürzel schließen')} autoFocus>
        <h2 id="shortcuts-title">{t('Tastenkürzel')}</h2>
      </DialogHeading>
      <div className="shortcut-groups">
        <section>
          <h3>{t('Werkzeuge')}</h3>
          <dl>
            {TOOLS.map(item => (
              <Row key={item.id} name={t(item.label)}>
                <kbd>{item.key}</kbd>
              </Row>
            ))}
          </dl>
        </section>
        <section>
          <h3>{t('Ansicht & Bearbeitung')}</h3>
          <dl>
            <Row name={t('Ansicht verschieben')}>
              <kbd>{t('Leertaste')}</kbd> {t('+ Ziehen')}
            </Row>
            <Row name={t('Ansicht verschieben')}>{t('Mittlere Maustaste')}</Row>
            <Row name={t('Zoom am Mauszeiger')}>{t('Mausrad')}</Row>
            <Row name={t('Vergrößern / verkleinern')}>
              <kbd>+</kbd> / <kbd>−</kbd>
            </Row>
            <Row name={t('Einpassen & zentrieren')}>
              <kbd>F</kbd> / <kbd>0</kbd>
            </Row>
            <Row name={t('Originalgröße (100 %)')}>
              <kbd>1</kbd>
            </Row>
            <Row name={t('Raster ein-/ausblenden')}>
              <kbd>{t('Umschalt G')}</kbd>
            </Row>
            <Row name={t('Rückgängig')}>
              <kbd>{t('Strg Z')}</kbd>
            </Row>
            <Row name={t('Wiederholen')}>
              <kbd>{t('Strg Umschalt Z')}</kbd>
            </Row>
            <Row name={t('Exportieren')}>
              <kbd>{t('Strg S')}</kbd>
            </Row>
            <Row name={t('Einstellungen')}>
              <kbd>{t('Strg ,')}</kbd>
            </Row>
            <Row name={t('Bibliothek ein-/ausblenden')}>
              <kbd>{t('Strg B')}</kbd>
            </Row>
            <Row name={t('Animationsleiste ein-/ausblenden')}>
              <kbd>{t('Strg J')}</kbd>
            </Row>
            <Row name={t('Auswahl löschen')}>
              <kbd>{t('Entf')}</kbd>
            </Row>
            <Row name={t('Auswahl / Aktion abbrechen')}>
              <kbd>{t('Esc')}</kbd>
            </Row>
            <Row name={t('Pixel kopieren')}>
              <kbd>M</kbd>
              {t(', dann')} <kbd>{t('Alt')}</kbd> {t('+ Ziehen')}
            </Row>
            <Row name={t('Alles auswählen / Auswahl aufheben')}>
              <kbd>{t('Strg A')}</kbd> / <kbd>{t('Strg D')}</kbd>
            </Row>
            <Row name={t('Auswahl erweitern / abziehen')}>
              <kbd>{t('Umschalt')}</kbd> / <kbd>{t('Alt')}</kbd> {t('+ Auswählen')}
            </Row>
            <Row name={t('Kopieren / Ausschneiden')}>
              <kbd>{t('Strg C')}</kbd> / <kbd>{t('Strg X')}</kbd>
            </Row>
            <Row name={t('Sichtbare Ebenen kopieren')}>
              <kbd>{t('Strg Umschalt C')}</kbd>
            </Row>
            <Row name={t('Einfügen / als neue Ebene')}>
              <kbd>{t('Strg V')}</kbd> / <kbd>{t('Strg Umschalt V')}</kbd>
            </Row>
            <Row name={t('Pinsel kleiner / größer')}>
              <kbd>&lt;</kbd> / <kbd>&gt;</kbd> {t('oder')} <kbd>[</kbd> / <kbd>]</kbd>
            </Row>
            <Row name={t('Farbe und Zweitfarbe tauschen')}>
              <kbd>X</kbd>
            </Row>
            <Row name={t('Zweitfarbe wählen')}>
              {t('Rechtsklick Palette,')} <kbd>{t('Alt')}</kbd> {t('+ Pipette')}
            </Row>
            <Row name={t('Polygon schließen')}>
              <kbd>{t('Enter')}</kbd> {t('/ Doppelklick')}
            </Row>
            <Row name={t('Vorheriger / nächster Frame')}>
              <kbd>,</kbd> / <kbd>.</kbd>
            </Row>
            <Row name={t('Animation abspielen / anhalten')}>
              <kbd>K</kbd>
            </Row>
            <Row name={t('Zwiebelhaut ein/aus')}>
              <kbd>{t('Umschalt O')}</kbd>
            </Row>
            <Row name={t('Diese Übersicht')}>
              <kbd>?</kbd>
            </Row>
          </dl>
        </section>
      </div>
      <p>
        {t(
          'Beim Schreiben und in Dialogen bleiben die Kürzel inaktiv. Das Pixelraster erscheint ab 400 % Zoom. Auf dem Mac ersetzt ⌘ die Strg-Taste.',
        )}
      </p>
    </Dialog>
  );
}

/** What a shortcut does and its keys. */
function Row({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div>
      <dt>{name}</dt>
      <dd>{children}</dd>
    </div>
  );
}
