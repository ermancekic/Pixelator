import { useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { getFrame, renderUnchecked } from '../core/engine';
import { framesFor } from '../core/export-layout';
import { exportUrl, gifDelayMs, gifScaleFits, planExport } from '../core/export-plan';
import type {
  ExportFile,
  ExportFormat,
  ExportKey,
  ExportRequest,
  GifContent,
  ImageContent,
  TilesetTarget,
} from '../core/export-plan';
import { PALETTE_FORMATS } from '../core/palette-formats';
import type { PaletteFormat } from '../core/palette-formats';
import type { AssetDetail, PixelDocument } from '../core/types';
import { msg, useT } from '../i18n';
import { Icon } from '../icons';
import { fitScale } from '../view-helpers';
import { Dialog, DialogHeading } from './Dialog';
import type { DialogControl } from './Dialog';

interface Options {
  scale: number;
  frameId: string;
  tag: string;
  columns: number;
  sheetJson: boolean;
  targets: TilesetTarget[];
  extrude: number;
  spacing: number;
  palette: PaletteFormat;
  background: 'checker' | 'dark' | 'light';
}
const DEFAULTS: Options = {
  scale: 1,
  frameId: '',
  tag: '',
  columns: 0,
  sheetJson: true,
  targets: ['tsx', 'tres'],
  extrude: 0,
  spacing: 0,
  palette: 'gpl',
  background: 'checker',
};
const STORAGE = 'pixelator.export';
const SCALES = [1, 2, 4, 8, 16];
const FORMATS: { id: ExportFormat; icon: string; title: string; description: string }[] = [
  { id: 'png', icon: 'image', title: msg('Bild (PNG)'), description: msg('Ein Frame mit echter Transparenz') },
  {
    id: 'sheet',
    icon: 'film',
    title: msg('Sprite-Sheet'),
    description: msg('Alle Frames in einem Bild, mit Aseprite-JSON'),
  },
  {
    id: 'gif',
    icon: 'play',
    title: msg('Animiertes GIF'),
    description: msg('Zum Teilen; spielt Richtung und Loop eines Tags'),
  },
  { id: 'tileset', icon: 'tile', title: msg('Tileset'), description: msg('Für Tiled, Godot und Unity') },
  { id: 'unity', icon: 'cube', title: msg('Unity'), description: msg('Bild mit Import-Einstellungen und Pivot') },
  { id: 'godot', icon: 'film', title: msg('Godot'), description: msg('Sheet mit SpriteFrames für AnimatedSprite2D') },
  {
    id: 'palette',
    icon: 'palette',
    title: msg('Palette'),
    description: msg('GIMP, JASC oder Hex für andere Programme'),
  },
  {
    id: 'aseprite',
    icon: 'layers',
    title: msg('Aseprite'),
    description: msg('Mit Ebenen, Frames und Tags, auch für Pixelorama und Unity'),
  },
  {
    id: 'project',
    icon: 'folder',
    title: msg('Projektdatei'),
    description: msg('Pixelator-JSON mit Verlauf zum Weiterbearbeiten'),
  },
];
const TILE_TARGETS: { id: TilesetTarget; label: string }[] = [
  { id: 'tsx', label: 'Tiled .tsx' },
  { id: 'tsj', label: 'Tiled .tsj' },
  { id: 'tres', label: 'Godot .tres' },
  { id: 'unity', label: 'Unity' },
];
/** Files shown as text next to the image, unless the plan only lists them. */
const TEXT_PREVIEWS: ExportKey[] = ['tsx', 'tsj', 'tres', 'gpl', 'hex', 'pal'];
const loadOptions = (): Options => {
  try {
    return { ...DEFAULTS, ...JSON.parse(window.localStorage.getItem(STORAGE) ?? '{}') };
  } catch {
    return DEFAULTS;
  }
};

type Image = { width: number; height: number; rgba: Uint8Array | Uint8ClampedArray };
type Animation = Pick<GifContent, 'frames' | 'loop'>;
interface ListedFile {
  name: string;
  url: string;
  detail?: string;
}

/** Export window: choose a format, adjust it while watching the exact result, then download its files. */
export function ExportDialog({
  control,
  detail,
  frameId,
  revisions,
  initialFormat,
}: {
  control: DialogControl;
  detail: AssetDetail;
  frameId: string;
  revisions: number;
  initialFormat?: ExportFormat;
}) {
  const t = useT();
  const { asset } = detail;
  const { name } = asset;
  const doc = detail.revision.document;
  const animated = doc.frames.length > 1;
  const tiles = !!doc.tileset;
  const gifTooLarge = !gifScaleFits(doc, 1);
  const available = (format: ExportFormat) => {
    if (format === 'gif') return animated && !gifTooLarge;
    if (format === 'sheet') return animated;
    if (format === 'tileset') return tiles;
    if (format === 'godot') return animated && !tiles;
    return format !== 'unity' || !tiles;
  };
  const [selected, setFormat] = useState<ExportFormat>(initialFormat ?? (tiles ? 'tileset' : 'png'));
  const format = available(selected) ? selected : 'png';
  const [options, setOptions] = useState<Options>(() => ({ ...loadOptions(), frameId }));
  const [view, setView] = useState<'image' | 'file'>('image');
  const [downloading, setDownloading] = useState(false);
  const set = (changes: Partial<Options>) => setOptions(current => ({ ...current, ...changes }));
  useEffect(() => {
    try {
      const { frameId: _frame, ...stored } = options;
      window.localStorage.setItem(STORAGE, JSON.stringify(stored));
    } catch {
      /* Defaults next time. */
    }
  }, [options]);
  const frame = doc.frames.find(item => item.id === options.frameId) ?? doc.frames[0];
  const tag = doc.tags.some(item => item.name === options.tag) ? options.tag : '';
  const frameIds = useMemo(() => framesFor(doc, tag || undefined), [doc, tag]);
  const columns =
    Number.isInteger(options.columns) && options.columns > 0
      ? Math.min(options.columns, frameIds.length)
      : frameIds.length;
  const scales = format === 'gif' ? SCALES.filter(value => gifScaleFits(doc, value)) : SCALES;
  const scale = scales.includes(options.scale) ? options.scale : scales[0];

  // The settings this window shows for the chosen format; the plan and the download links read the same request.
  const request = useMemo((): ExportRequest => {
    const picked = { tag: tag || undefined, columns: options.columns > 0 ? columns : undefined };
    if (format === 'png') return { format, frameId: animated ? frame.id : undefined, scale };
    if (format === 'gif') return { format, tag: picked.tag, scale };
    if (format === 'sheet') return { format, ...picked, scale, sheetJson: options.sheetJson };
    if (format === 'unity') return animated ? { format, ...picked } : { format };
    if (format === 'godot') return { format, ...picked };
    if (format === 'tileset')
      return { format, extrude: options.extrude, spacing: options.spacing, targets: options.targets };
    if (format === 'palette') return { format, palette: options.palette };
    return { format };
  }, [format, options, animated, frame.id, tag, columns, scale]);

  // Every format lists its files and previews exactly what the first one contains.
  const plan = useMemo((): {
    files: ListedFile[];
    image?: ImageContent;
    text?: { name: string; content: string };
    animation?: Animation;
    summary?: [string, string][];
  } => {
    const files = planExport(detail, request);
    const first = files[0].content();
    const describe = (file: ExportFile, index: number): string | undefined => {
      if (index === 0 && (first.kind === 'image' || first.kind === 'gif'))
        return `${first.width * first.scale} × ${first.height * first.scale} px${first.kind === 'image' && first.tiles !== undefined ? ` · ${t(first.tiles === 1 ? '1 Kachel' : '{count} Kacheln', { count: first.tiles })}` : ''}`;
      if (file.key === 'json') return t('Projekt mit diesem Asset');
      if (file.key === 'aseprite') return t('Ebenen, Frames und Tags');
      if (file.key === 'sheet-json') return 'Aseprite JSON';
      if (format === 'tileset') return TILE_TARGETS.find(item => item.id === file.key)?.label;
      if (file.key === 'unity') return t('Import-Einstellungen');
      if (file.key === 'tres') return 'SpriteFrames';
      return t(doc.palette.length === 2 ? '1 Farbe' : '{count} Farben', { count: doc.palette.length - 1 });
    };
    const textFile = files.find(file => TEXT_PREVIEWS.includes(file.key));
    const body = textFile?.content();
    return {
      files: files.map((file, index) => ({
        name: file.name,
        url: exportUrl(detail, file, request),
        detail: describe(file, index),
      })),
      ...(first.kind === 'image' ? { image: first } : {}),
      ...(first.kind === 'gif' ? { animation: first } : {}),
      ...(textFile && body && body.kind !== 'listed'
        ? {
            text: {
              name: textFile.name,
              content:
                body.kind === 'text' ? body.text : JSON.stringify(body.kind === 'data' ? body.value : null, null, 2),
            },
          }
        : {}),
      ...(format === 'project' || format === 'aseprite'
        ? {
            summary: [
              [t('Größe'), `${doc.width} × ${doc.height} px`],
              [t('Ebenen'), String(doc.layers.length)],
              [t('Frames'), String(doc.frames.length)],
              [t('Tags'), String(doc.tags.length)],
              [t('Farben'), String(doc.palette.length - 1)],
              [t('Revisionen'), String(revisions)],
              ...(doc.tileset
                ? [[t('Kacheln'), `${doc.tileset.tileWidth} × ${doc.tileset.tileHeight}`] as [string, string]]
                : []),
            ] as [string, string][],
          }
        : {}),
    };
  }, [detail, request, format, asset.id, doc, revisions, t]);

  const download = async () => {
    setDownloading(true);
    // Browsers accept consecutive downloads from one click; a short pause keeps them in order.
    for (const file of plan.files) {
      const link = window.document.createElement('a');
      link.href = file.url;
      link.download = file.name;
      window.document.body.append(link);
      link.click();
      link.remove();
      await new Promise(resolve => setTimeout(resolve, 250));
    }
    setDownloading(false);
    control.close();
  };
  const outputPixels = plan.image ? plan.image.width * plan.image.height * plan.image.scale ** 2 : 0;
  const showText = !!plan.text && (view === 'file' || !plan.image);
  return (
    <Dialog name="export" className="export-modal" control={control}>
      <form
        className="export-dialog"
        onSubmit={event => {
          event.preventDefault();
          if (!downloading && plan.files.length) void download();
        }}
      >
        <DialogHeading closeLabel={t('Export schließen')} type="button">
          <div>
            <h2 id="export-title">{t('Exportieren')}</h2>
            <p className="export-subtitle">{name}</p>
          </div>
        </DialogHeading>
        <div className="export-layout">
          <nav className="export-formats" aria-label={t('Format')}>
            {FORMATS.map(item => {
              const enabled = available(item.id);
              const reason =
                item.id === 'gif' && gifTooLarge
                  ? t('GIF erlaubt höchstens 65535 Pixel pro Seite.')
                  : item.id === 'tileset'
                    ? t('Kein Kachelraster')
                    : item.id === 'unity' || (item.id === 'godot' && tiles)
                      ? t('Im Tileset-Export enthalten')
                      : t('Nur für Animationen');
              return (
                <button
                  type="button"
                  key={item.id}
                  className={`export-format${format === item.id ? ' selected' : ''}`}
                  aria-pressed={format === item.id}
                  disabled={!enabled}
                  title={enabled ? undefined : reason}
                  onClick={() => {
                    setFormat(item.id);
                    setView('image');
                  }}
                >
                  <Icon name={item.icon} size={18} />
                  <span>
                    <strong>{t(item.title)}</strong>
                    <small>{enabled ? t(item.description) : reason}</small>
                  </span>
                </button>
              );
            })}
          </nav>
          <div className="export-main">
            <div className="export-options">
              {(format === 'png' || format === 'sheet' || format === 'gif') && (
                <Field label={t('Größe')}>
                  <Segments
                    value={scale}
                    options={scales.map(value => ({ value, label: `${value}×` }))}
                    onChange={scale => set({ scale })}
                  />
                </Field>
              )}
              {format === 'png' && animated && (
                <Field label={t('Frame')}>
                  <Segments
                    value={frame.id}
                    options={doc.frames.map((item, i) => ({ value: item.id, label: String(i + 1) }))}
                    onChange={id => set({ frameId: id })}
                  />
                </Field>
              )}
              {(format === 'sheet' || format === 'gif' || format === 'godot' || (format === 'unity' && animated)) &&
                doc.tags.length > 0 && (
                  <Field label={t('Frames')}>
                    <Segments
                      value={tag}
                      options={[
                        { value: '', label: t('Alle') },
                        ...doc.tags.map(item => ({ value: item.name, label: item.name })),
                      ]}
                      onChange={value => set({ tag: value })}
                    />
                  </Field>
                )}
              {(format === 'sheet' || format === 'godot' || (format === 'unity' && animated)) &&
                frameIds.length > 1 && (
                  <Field label={t('Spalten')}>
                    <input
                      type="number"
                      min="1"
                      max={frameIds.length}
                      step={1}
                      value={columns}
                      onChange={event => {
                        const value = Number(event.target.value);
                        if (Number.isInteger(value) && value >= 1 && value <= frameIds.length) set({ columns: value });
                      }}
                    />
                    <span className="export-hint">
                      {t(Math.ceil(frameIds.length / columns) === 1 ? '1 Zeile' : '{rows} Zeilen', {
                        rows: Math.ceil(frameIds.length / columns),
                      })}
                    </span>
                  </Field>
                )}
              {format === 'sheet' && (
                <Field label={t('Dateien')}>
                  <label className="export-check">
                    <input
                      type="checkbox"
                      checked={options.sheetJson}
                      onChange={event => set({ sheetJson: event.target.checked })}
                    />{' '}
                    {t('Aseprite-JSON mit Frames und Tags')}
                  </label>
                </Field>
              )}
              {format === 'tileset' && (
                <>
                  <Field label={t('Ziele')}>
                    {TILE_TARGETS.map(target => (
                      <label key={target.id} className="export-check">
                        <input
                          type="checkbox"
                          checked={options.targets.includes(target.id)}
                          onChange={event =>
                            set({
                              targets: event.target.checked
                                ? [...options.targets, target.id]
                                : options.targets.filter(item => item !== target.id),
                            })
                          }
                        />{' '}
                        {target.label}
                      </label>
                    ))}
                  </Field>
                  <Field label={t('Kanten wiederholen')}>
                    <Segments
                      value={options.extrude}
                      options={[0, 1, 2].map(value => ({ value, label: `${value} px` }))}
                      onChange={extrude => set({ extrude })}
                    />
                  </Field>
                  <Field label={t('Abstand')}>
                    <Segments
                      value={options.spacing}
                      options={[0, 1, 2].map(value => ({ value, label: `${value} px` }))}
                      onChange={spacing => set({ spacing })}
                    />
                  </Field>
                </>
              )}
              {format === 'palette' && (
                <Field label={t('Format')}>
                  <Segments
                    value={options.palette}
                    options={(Object.keys(PALETTE_FORMATS) as PaletteFormat[]).map(value => ({
                      value,
                      label: PALETTE_FORMATS[value].label,
                    }))}
                    onChange={palette => set({ palette })}
                  />
                </Field>
              )}
              {format === 'unity' && (
                <p className="export-hint">
                  {animated
                    ? t(
                        'Animationen werden als Sprite-Sheet mit einem Sprite pro Frame und einem Clip pro Tag beschrieben.',
                      )
                    : t('Ein Sprite mit Point-Filter, ohne Kompression, mit Pivot.')}
                </p>
              )}
              {format === 'godot' && (
                <p className="export-hint">
                  {t(
                    'Eine Animation pro Tag, mit Dauer, Richtung und Loop. Beide Dateien im selben Ordner ablegen und die .tres einem AnimatedSprite2D zuweisen.',
                  )}
                </p>
              )}
              {format === 'tileset' && (
                <p className="export-hint">
                  {t('Bild und Beschreibung im selben Ordner ablegen; sie verweisen per Dateinamen aufeinander.')}
                </p>
              )}
            </div>
            <div className="export-preview">
              <div className="export-preview-bar">
                {plan.image && plan.text ? (
                  <Segments
                    value={view}
                    options={[
                      { value: 'image' as const, label: t('Bild') },
                      { value: 'file' as const, label: plan.text.name },
                    ]}
                    onChange={setView}
                  />
                ) : (
                  <span>{t('Vorschau')}</span>
                )}
                {!showText && (plan.image || plan.animation) && (
                  <Segments
                    value={options.background}
                    options={[
                      { value: 'checker' as const, label: t('Schachbrett') },
                      { value: 'dark' as const, label: t('Dunkel') },
                      { value: 'light' as const, label: t('Hell') },
                    ]}
                    onChange={background => set({ background })}
                  />
                )}
              </div>
              {showText ? (
                <pre className="export-text" aria-label={plan.text!.name}>
                  {plan.text!.content}
                </pre>
              ) : plan.summary ? (
                <dl className="export-summary">
                  {plan.summary.map(([label, value]) => (
                    <div key={label}>
                      <dt>{label}</dt>
                      <dd>{value}</dd>
                    </div>
                  ))}
                </dl>
              ) : (
                <PreviewCanvas
                  doc={doc}
                  image={plan.image}
                  animation={plan.animation}
                  background={options.background}
                  label={t('Exportvorschau')}
                />
              )}
            </div>
          </div>
        </div>
        <div className="export-footer">
          <ul className="export-files" aria-label={t('Dateien')}>
            {plan.files.map(file => (
              <li key={file.name}>
                <Icon name="download" size={13} />
                <a href={file.url} download={file.name}>
                  {file.name}
                </a>
                {file.detail && <span>{file.detail}</span>}
              </li>
            ))}
          </ul>
          {outputPixels > 16_777_216 && <p className="form-hint">{t('Sehr große Ausgabe; der Export kann dauern.')}</p>}
          <div className="modal-actions">
            <button className="button" type="button" onClick={control.close}>
              {t('Abbrechen')}
            </button>
            <button className="button primary" type="submit" autoFocus disabled={downloading || !plan.files.length}>
              <Icon name="download" size={16} />
              {downloading
                ? t('Wird exportiert …')
                : plan.files.length > 1
                  ? t('{count} Dateien exportieren', { count: plan.files.length })
                  : t('Exportieren')}
            </button>
          </div>
        </div>
      </form>
    </Dialog>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="export-field">
      <span className="export-label">{label}</span>
      <div className="export-control">{children}</div>
    </div>
  );
}

function Segments<T extends string | number>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="segmented" role="radiogroup">
      {options.map(option => (
        <button
          type="button"
          key={String(option.value)}
          role="radio"
          aria-checked={value === option.value}
          className={value === option.value ? 'selected' : ''}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

/** Draws the export at 1× and scales it to fit the box; integer factors stay crisp. GIFs play with their real durations. */
function PreviewCanvas({
  doc,
  image,
  animation,
  background,
  label,
}: {
  doc: PixelDocument;
  image?: Image;
  animation?: Animation;
  background: string;
  label: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ width: 0, height: 0 });
  useEffect(() => {
    const element = boxRef.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) =>
      setBox({ width: entry.contentRect.width, height: entry.contentRect.height }),
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const width = image?.width ?? doc.width,
    height = image?.height ?? doc.height;
  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext('2d');
    if (!canvas || !context) return;
    canvas.width = width;
    canvas.height = height;
    const draw = (rgba: Uint8Array | Uint8ClampedArray) =>
      context.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
    if (image) {
      draw(image.rgba);
      return;
    }
    if (!animation?.frames.length) return;
    let index = 0;
    let timer = 0;
    const step = () => {
      const frame = animation.frames[index++];
      draw(renderUnchecked(doc, getFrame(doc, frame.frameId)));
      if (index === animation.frames.length) {
        if (!animation.loop) return;
        index = 0;
      }
      timer = window.setTimeout(step, gifDelayMs(frame.durationMs));
    };
    step();
    return () => window.clearTimeout(timer);
  }, [image, animation, doc, width, height]);
  const zoom = fitScale(width, height, box.width - 24, box.height - 24);
  return (
    <div ref={boxRef} className={`export-canvas-box ${background === 'checker' ? 'checker' : `preview-${background}`}`}>
      <canvas
        ref={canvasRef}
        role="img"
        aria-label={label}
        style={{ width: width * zoom, height: height * zoom, imageRendering: zoom >= 1 ? 'pixelated' : 'auto' }}
      />
      <span className="export-zoom">{Math.round(zoom * 100)} %</span>
    </div>
  );
}
