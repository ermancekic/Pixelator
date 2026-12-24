import type { CSSProperties } from 'react';
import { tagHue, tagLanes, totalDuration } from './animation-helpers';
import type { LoopMode } from './animation-helpers';
import { Miniature } from './AssetPreview';
import { MAX_FRAME_MS, MAX_FRAMES, MIN_FRAME_MS } from './core/limits';
import type { PixelDocument } from './core/types';
import type { Frames } from './hooks/useFrames';
import { msg, useT } from './i18n';
import { Icon, IconButton } from './icons';
import { TAG_DIRECTIONS } from './labels';
import { ResizablePanel } from './ResizablePanel';

const CELL = 54;
const loopLabels: Record<LoopMode, string> = { once: msg('Einmal'), cycle: msg('Schleife'), pingpong: 'Ping-Pong' };

/** Frame strip with tag lanes, playback controls and frame commands. */
export function Timeline({
  doc,
  frames,
  editable,
  onEditTags,
}: {
  doc: PixelDocument;
  frames: Frames;
  editable: boolean;
  onEditTags: () => void;
}) {
  const t = useT();
  const { frameId, index, playingId, onion, setOnion } = frames;
  const frame = doc.frames[index];
  const lanes = tagLanes(doc.tags);
  const laneCount = Math.max(0, ...lanes.map(item => item.lane + 1));
  const grid = { gridTemplateColumns: `repeat(${doc.frames.length}, ${CELL}px)` } as CSSProperties;
  const commitDuration = (value: string) => {
    const durationMs = Number(value);
    if (
      Number.isInteger(durationMs) &&
      durationMs >= MIN_FRAME_MS &&
      durationMs <= MAX_FRAME_MS &&
      durationMs !== frame.durationMs
    )
      frames.setDuration(durationMs);
  };
  return (
    <ResizablePanel
      id="timeline"
      label={t('Animationsleiste')}
      className="editor-panel timeline"
      edge="top"
      minSize={105}
      flexiblePanel=".editor-workspace"
    >
      <div className="panel-bar">
        <div className="bar-scroll">
          <span className="panel-title">
            <Icon name="film" size={14} /> Frame {index + 1}/{doc.frames.length}
            <span className="muted">{totalDuration(doc.frames)} ms</span>
          </span>
          <IconButton
            icon={playingId ? 'pause' : 'play'}
            label={playingId ? t('Pause (K)') : t('Abspielen (K)')}
            active={!!playingId}
            disabled={doc.frames.length < 2}
            onClick={frames.togglePlay}
          />
          <select
            aria-label={t('Wiedergabemodus')}
            value={frames.loop}
            onChange={event => frames.setLoop(event.target.value as LoopMode)}
          >
            {(Object.keys(loopLabels) as LoopMode[]).map(mode => (
              <option key={mode} value={mode}>
                {t(loopLabels[mode])}
              </option>
            ))}
          </select>
          <label className="inline-check" title={t('Nur den Tag des aktuellen Frames abspielen')}>
            <input
              type="checkbox"
              checked={frames.onlyTag}
              onChange={event => frames.setOnlyTag(event.target.checked)}
            />{' '}
            {t('Nur Tag')}
          </label>
          <span className="toolbar-divider" />
          <span className="timeline-onion" title={t('Zwiebelhaut: vorherige Frames blau, folgende rot (Umschalt+O)')}>
            <Icon name="onion" size={14} />
            <select
              aria-label={t('Zwiebelhaut vorher')}
              value={onion.before}
              onChange={event => setOnion({ ...onion, before: Number(event.target.value) })}
            >
              {[0, 1, 2, 3].map(value => (
                <option key={value} value={value}>
                  −{value}
                </option>
              ))}
            </select>
            <select
              aria-label={t('Zwiebelhaut nachher')}
              value={onion.after}
              onChange={event => setOnion({ ...onion, after: Number(event.target.value) })}
            >
              {[0, 1, 2, 3].map(value => (
                <option key={value} value={value}>
                  +{value}
                </option>
              ))}
            </select>
          </span>
        </div>
        <div className="bar-end">
          <label className="timeline-duration">
            {t('Dauer')}
            <input
              key={`${frame.id}-${frame.durationMs}`}
              type="number"
              aria-label={t('Frame-Dauer in Millisekunden')}
              min={MIN_FRAME_MS}
              max={MAX_FRAME_MS}
              step="10"
              defaultValue={frame.durationMs}
              disabled={!editable}
              onBlur={event => commitDuration(event.target.value)}
              onKeyDown={event => {
                if (event.key === 'Enter') commitDuration(event.currentTarget.value);
              }}
            />
            ms
          </label>
          <IconButton
            icon="plus"
            label={t('Leeren Frame einfügen')}
            disabled={!editable || doc.frames.length >= MAX_FRAMES}
            onClick={frames.add}
          />
          <IconButton
            icon="copy"
            label={t('Frame duplizieren')}
            disabled={!editable || doc.frames.length >= MAX_FRAMES}
            onClick={frames.duplicate}
          />
          <IconButton
            icon="chevron-left"
            label={t('Frame nach links (früher)')}
            disabled={!editable || index === 0}
            onClick={() => frames.move(-1)}
          />
          <IconButton
            icon="chevron-right"
            label={t('Frame nach rechts (später)')}
            disabled={!editable || index === doc.frames.length - 1}
            onClick={() => frames.move(1)}
          />
          <IconButton
            icon="trash"
            label={t('Frame löschen')}
            disabled={!editable || doc.frames.length < 2}
            onClick={frames.remove}
          />
          <IconButton icon="tag" label={t('Tags bearbeiten')} disabled={!editable} onClick={onEditTags} />
        </div>
      </div>
      <div className="timeline-track">
        {laneCount > 0 && (
          <div className="timeline-tags" style={{ ...grid, gridTemplateRows: `repeat(${laneCount}, 15px)` }}>
            {lanes.map(({ tag, lane }) => (
              <span
                key={tag.name}
                className="timeline-tag"
                title={`${tag.name}: ${t('Frame {from}–{to}', { from: tag.from + 1, to: tag.to + 1 })}, ${t(TAG_DIRECTIONS[tag.direction])}${tag.loop ? `, ${t('Schleife')}` : ''}`}
                style={
                  {
                    gridColumn: `${tag.from + 1} / ${tag.to + 2}`,
                    gridRow: lane + 1,
                    '--tag-hue': tagHue(tag.name),
                  } as CSSProperties
                }
              >
                {tag.name}
              </span>
            ))}
          </div>
        )}
        <div className="timeline-frames" style={grid} role="listbox" aria-label="Frames">
          {doc.frames.map((item, i) => (
            <button
              key={item.id}
              role="option"
              aria-selected={item.id === frameId}
              className={`timeline-frame${item.id === frameId ? ' selected' : ''}${item.id === playingId ? ' playing' : ''}`}
              title={`${item.id} · ${item.durationMs} ms`}
              onClick={() => frames.select(item.id)}
            >
              <span className="timeline-thumb checker">
                <Miniature doc={doc} frameId={item.id} thumbnail />
              </span>
              <span className="timeline-frame-label">
                {i + 1}
                <small>{item.durationMs}</small>
              </span>
            </button>
          ))}
        </div>
      </div>
    </ResizablePanel>
  );
}
