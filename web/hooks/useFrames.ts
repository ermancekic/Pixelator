import { useEffect, useState } from 'react';
import { nextFrameId, nextPlayback, playbackRange } from '../animation-helpers';
import type { LoopMode, OnionSettings, Playback } from '../animation-helpers';
import type { Operation } from '../core/types';
import { t } from '../i18n';
import type { AssetSession, DocumentListener } from './useAssetSession';

export type Frames = ReturnType<typeof useFrames>;

/** The frame on screen, playback, onion skin and the commands of the timeline. */
export function useFrames({ document, apply }: Pick<AssetSession, 'document' | 'apply'>) {
  const [chosenId, setChosenId] = useState('');
  const [playback, setPlayback] = useState<Playback | null>(null);
  const [loop, setLoop] = useState<LoopMode>('cycle');
  const [onlyTag, setOnlyTag] = useState(false);
  const [onion, setOnion] = useState<OnionSettings>({ before: 0, after: 0 });
  const playingId = (playback && document?.frames[playback.index]?.id) ?? null;
  const frame = document?.frames.find(item => item.id === (playingId ?? chosenId)) ?? document?.frames[0];
  const frameId = frame?.id ?? '';
  const index = document && frame ? document.frames.indexOf(frame) : 0;
  const animated = (document?.frames.length ?? 0) > 1;

  useEffect(() => {
    if (!playback || !document) return;
    const playing = document.frames[playback.index];
    if (!playing) {
      setPlayback(null);
      return;
    }
    // Each frame stays visible for its own duration, like Pixelorama's one-shot animation timer.
    const timer = window.setTimeout(() => {
      const next = nextPlayback(
        playback,
        playbackRange(document.frames.length, document.tags, playback.index, onlyTag),
        loop,
      );
      setChosenId(document.frames[next.index]?.id ?? '');
      setPlayback(next.playing ? next : null);
    }, playing.durationMs);
    return () => window.clearTimeout(timer);
  }, [playback, document, loop, onlyTag]);

  const documentChanged: DocumentListener = change => {
    if (change !== 'opening' && change !== 'closed') return;
    setChosenId('');
    setPlayback(null);
  };
  const stop = () => setPlayback(null);
  const select = (id: string) => {
    stop();
    setChosenId(id);
  };
  /** Changes frames and then shows the given one. */
  const change = async (operations: Operation[], label: string, showId?: string) => {
    stop();
    if ((await apply(operations, label)) && showId) setChosenId(showId);
  };
  const add = () => {
    if (!document || !frame) return;
    const id = nextFrameId(document.frames);
    void change([{ op: 'add_frame', id, index: index + 1, durationMs: frame.durationMs }], t('Frame eingefügt'), id);
  };
  const duplicate = () => {
    if (!document) return;
    const id = nextFrameId(document.frames);
    void change([{ op: 'duplicate_frame', frameId, id }], t('Frame dupliziert'), id);
  };
  const remove = () => {
    if (!document || !animated) return;
    const question = t('Frame {number} löschen? Du kannst die Änderung rückgängig machen.', { number: index + 1 });
    if (!window.confirm(question)) return;
    const neighbor = document.frames[index + 1] ?? document.frames[index - 1];
    void change([{ op: 'remove_frame', frameId }], t('Frame gelöscht'), neighbor?.id);
  };
  const move = (delta: -1 | 1) => {
    if (!document) return;
    const frameIds = document.frames.map(item => item.id);
    const target = index + delta;
    if (target < 0 || target >= frameIds.length) return;
    [frameIds[index], frameIds[target]] = [frameIds[target], frameIds[index]];
    void change([{ op: 'reorder_frames', frameIds }], t('Frame verschoben'));
  };
  return {
    frame,
    frameId,
    index,
    animated,
    playing: !!playback,
    /** The frame playback shows right now, or null. */
    playingId,
    loop,
    setLoop,
    onlyTag,
    setOnlyTag,
    onion,
    setOnion,
    onionVisible: animated && (onion.before > 0 || onion.after > 0),
    toggleOnion: () =>
      setOnion(current => (current.before || current.after ? { before: 0, after: 0 } : { before: 1, after: 0 })),
    documentChanged,
    stop,
    select,
    step: (delta: 1 | -1) => {
      if (!document) return;
      const count = document.frames.length;
      select(document.frames[(index + delta + count) % count].id);
    },
    togglePlay: () => {
      if (playback) stop();
      else if (animated) setPlayback({ index, direction: 1, playing: true });
    },
    add,
    duplicate,
    remove,
    move,
    setDuration: (durationMs: number) =>
      void change([{ op: 'frame_duration', frameIds: [frameId], durationMs }], t('Frame-Dauer geändert')),
  };
}
