import type { ReactNode } from 'react';
import { PATTERNS } from '../drawing-helpers';
import type { ToolOptions as Options, Tools } from '../hooks/useToolOptions';
import { useT } from '../i18n';
import { BRUSH_TOOLS, MAX_BRUSH, MIRROR_TOOLS, PATTERN_TOOLS, SELECT_TOOLS, toolLabel } from '../tools';

/** The options of the chosen tool. */
export function ToolOptions({ tools }: { tools: Tools }) {
  const t = useT();
  const { tool, set } = tools;
  return (
    <div className="bar-scroll">
      <span className="toolbar-label">{t(toolLabel(tool))}</span>
      {BRUSH_TOOLS.includes(tool) && (
        <>
          <Choice
            text={t('Größe')}
            label={t('Pinselgröße')}
            title={t('Pinselgröße (< und >)')}
            value={tools.brushSize}
            onChange={value => set({ brushSize: Number(value) })}
          >
            {Array.from({ length: MAX_BRUSH }, (_, i) => i + 1).map(size => (
              <option key={size} value={size}>
                {size} px
              </option>
            ))}
          </Choice>
          {tools.brushSize > 1 && (
            <Choice
              text={t('Form')}
              label={t('Pinselform')}
              value={tools.brushShape}
              onChange={value => set({ brushShape: value as Options['brushShape'] })}
            >
              <option value="square">{t('Quadrat')}</option>
              <option value="circle">{t('Kreis')}</option>
            </Choice>
          )}
        </>
      )}
      {tool === 'shade' && (
        <>
          <Choice
            text={t('Richtung')}
            label={t('Schattierrichtung')}
            value={tools.shadeDirection}
            onChange={value => set({ shadeDirection: Number(value) as 1 | -1 })}
          >
            <option value={1}>{t('Aufhellen')}</option>
            <option value={-1}>{t('Abdunkeln')}</option>
          </Choice>
          <Choice
            text={t('Rampe')}
            label={t('Farbrampe')}
            title={t('Reihenfolge, in der Farben heller oder dunkler werden')}
            value={tools.shadeOrder}
            onChange={value => set({ shadeOrder: value as Options['shadeOrder'] })}
          >
            <option value="palette">{t('Palettenreihenfolge')}</option>
            <option value="luminance">{t('Helligkeit')}</option>
          </Choice>
        </>
      )}
      {MIRROR_TOOLS.includes(tool) && (
        <>
          <Check
            checked={tools.mirrorX}
            onChange={mirrorX => set({ mirrorX })}
            title={t('Beim Zeichnen um die senkrechte Leinwandmitte spiegeln')}
          >
            {t('Links/rechts')}
          </Check>
          <Check
            checked={tools.mirrorY}
            onChange={mirrorY => set({ mirrorY })}
            title={t('Beim Zeichnen um die waagerechte Leinwandmitte spiegeln')}
          >
            {t('Oben/unten')}
          </Check>
        </>
      )}
      {tool === 'pencil' && tools.brushSize === 1 && (
        <Check
          checked={tools.pixelPerfect}
          onChange={pixelPerfect => set({ pixelPerfect })}
          title={t('Überflüssige Eckpixel aus dem aktuellen Stiftstrich entfernen')}
        >
          Pixel-Perfect
        </Check>
      )}
      {PATTERN_TOOLS.includes(tool) && (
        <>
          <Choice
            text={t('Muster')}
            label={t('Dithering-Muster')}
            title={t('Dithering-Muster, an der Leinwand ausgerichtet')}
            value={tools.pattern}
            onChange={value => set({ pattern: value as Options['pattern'] })}
          >
            {PATTERNS.map(item => (
              <option key={item.id} value={item.id}>
                {t(item.label)}
              </option>
            ))}
          </Choice>
          {tools.pattern !== 'solid' && (
            <Check
              checked={tools.patternSecondary}
              onChange={patternSecondary => set({ patternSecondary })}
              title={t('Lücken des Musters mit der Zweitfarbe füllen (Rechtsklick auf eine Palettenfarbe)')}
            >
              {t('Zweitfarbe')}
            </Check>
          )}
        </>
      )}
      {(tool === 'fill' || tool === 'wand') && (
        <>
          <Check checked={tools.contiguous} onChange={contiguous => set({ contiguous })}>
            {t('Zusammenhängend')}
          </Check>
          <Choice
            text={t('Referenz')}
            label={t('Füllreferenz')}
            value={tools.reference}
            onChange={value => set({ reference: value as Options['reference'] })}
          >
            <option value="layer">{t('Aktive Ebene')}</option>
            <option value="composite">{t('Sichtbare Ebenen')}</option>
          </Choice>
        </>
      )}
      {(tool === 'rect' || tool === 'ellipse' || tool === 'polygon') && (
        <Check checked={tools.filled} onChange={filled => set({ filled })}>
          {t('Gefüllt')}
        </Check>
      )}
      {tool === 'polygon' && <span className="toolbar-hint">{t('Klick: Ecke · Enter/Doppelklick: schließen')}</span>}
      {SELECT_TOOLS.includes(tool) && <span className="toolbar-hint">{t('Umschalt: hinzufügen · Alt: abziehen')}</span>}
      {tool === 'move' && (
        <Check checked={tools.copy} onChange={copy => set({ copy })} title={t('Alternativ Alt beim Ziehen halten')}>
          {t('Kopieren')} <span className="toolbar-hint">{t('(Alt + Ziehen)')}</span>
        </Check>
      )}
    </div>
  );
}

function Check({
  checked,
  onChange,
  title,
  children,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  title?: string;
  children: ReactNode;
}) {
  return (
    <label className="inline-check" title={title}>
      <input type="checkbox" checked={checked} onChange={event => onChange(event.target.checked)} /> {children}
    </label>
  );
}

/** A select with its name beside it; `children` are its options. */
export function Choice({
  text,
  label,
  title,
  value,
  onChange,
  disabled,
  children,
}: {
  text: string;
  label: string;
  title?: string;
  value: string | number;
  onChange: (value: string) => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <label className="inline-check" title={title}>
      {text}{' '}
      <select aria-label={label} value={value} onChange={event => onChange(event.target.value)} disabled={disabled}>
        {children}
      </select>
    </label>
  );
}
