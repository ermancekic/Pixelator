import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import type { PixelDocument } from '../core/types';
import { createPanPreview, fitCanvas, panFromDrag, zoomAt } from '../view-helpers';
import type { CanvasView, Point, Tool } from '../view-helpers';
import type { DocumentListener } from './useAssetSession';

export type View = ReturnType<typeof useCanvasView>;

/** Zoom and position of the canvas on the stage. Panning and drawing share the pointer, so each ends or waits for the other. */
export function useCanvasView({
  document,
  tool,
  blocked,
  loading,
  drawing,
}: {
  document: PixelDocument | undefined;
  tool: Tool;
  /** Whether a dialog covers the stage. */
  blocked: boolean;
  loading: boolean;
  drawing: { stroking: () => boolean; cancel: () => void; leave: () => void };
}) {
  const stage = useRef<HTMLDivElement>(null);
  const artboard = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<CanvasView>({ zoom: 12, pan: { x: 0, y: 0 } });
  const [spaceHeld, setSpaceHeld] = useState(false);
  const [panning, setPanning] = useState(false);
  const drag = useRef<{
    pointerId: number;
    start: Point;
    pan: Point;
    preview: ReturnType<typeof createPanPreview>;
  } | null>(null);
  const fitPending = useRef(false);

  const stopPan = () => {
    const pan = drag.current;
    if (!pan) return;
    drag.current = null;
    const position = pan.preview.finish();
    setView(current => ({ ...current, pan: position }));
    setPanning(false);
    if (stage.current?.hasPointerCapture(pan.pointerId)) stage.current.releasePointerCapture(pan.pointerId);
  };
  /** Whether the pointer is drawing or panning; zoom, undo and most keys wait until it is done. */
  const dragging = () => drawing.stroking() || !!drag.current;
  /** Ends whatever the pointer is doing without keeping an unfinished drawing. */
  const interrupt = () => {
    drawing.cancel();
    stopPan();
  };

  const fitStage = ({ width, height }: PixelDocument) => {
    const area = stage.current!.getBoundingClientRect();
    setView(fitCanvas(width, height, area.width, area.height));
  };
  // Fit a newly opened asset after layout, once the timeline below the stage has taken its height.
  useLayoutEffect(() => {
    if (!fitPending.current || !document) return;
    fitPending.current = false;
    fitStage(document);
  }, [document]);

  const release = useEffectEvent(() => {
    setSpaceHeld(false);
    interrupt();
  });
  useEffect(() => {
    if (blocked) release();
  }, [blocked]);
  useEffect(() => {
    const visibility = () => {
      if (window.document.hidden) release();
    };
    window.addEventListener('blur', release);
    window.document.addEventListener('visibilitychange', visibility);
    return () => {
      window.removeEventListener('blur', release);
      window.document.removeEventListener('visibilitychange', visibility);
    };
  }, []);

  const wheel = useEffectEvent((event: WheelEvent) => {
    if (!document || blocked || loading || event.deltaY === 0) return;
    event.preventDefault();
    if (dragging()) return;
    const area = stage.current!.getBoundingClientRect();
    const anchor = { x: event.clientX - area.left - area.width / 2, y: event.clientY - area.top - area.height / 2 };
    setView(current => zoomAt(current, current.zoom + (event.deltaY < 0 ? 1 : -1), anchor));
  });
  // React listens to the wheel passively, but the page must not scroll along.
  useEffect(() => {
    const element = stage.current!;
    element.addEventListener('wheel', wheel, { passive: false });
    return () => element.removeEventListener('wheel', wheel);
  }, []);

  const startPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const wanted = event.button === 1 || (event.button === 0 && (spaceHeld || tool === 'pan'));
    if (!document || !artboard.current || loading || blocked || drag.current || !event.isPrimary || !wanted) return;
    event.preventDefault();
    event.stopPropagation();
    drawing.cancel();
    drawing.leave();
    drag.current = {
      pointerId: event.pointerId,
      start: { x: event.clientX, y: event.clientY },
      pan: view.pan,
      preview: createPanPreview(artboard.current, view.pan),
    };
    event.currentTarget.setPointerCapture(event.pointerId);
    event.currentTarget.focus({ preventScroll: true });
    setPanning(true);
  };
  const movePan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const pan = drag.current;
    if (pan?.pointerId !== event.pointerId) return;
    event.preventDefault();
    pan.preview.move(panFromDrag(pan.pan, pan.start, { x: event.clientX, y: event.clientY }));
  };
  const endPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (drag.current?.pointerId !== event.pointerId) return;
    if (event.type === 'pointerup') movePan(event);
    stopPan();
  };

  const documentChanged: DocumentListener = change => {
    if (change !== 'viewed' && change !== 'renamed') stopPan();
    if (change === 'opened') fitPending.current = true;
  };
  return {
    stage,
    artboard,
    zoom: view.zoom,
    /** How far the canvas is moved from the middle of the stage. */
    offset: view.pan,
    panning,
    /** Whether the next drag moves the view instead of drawing. */
    panReady: spaceHeld || tool === 'pan',
    /** The space bar turns every tool into the pan tool while it is held. */
    holdSpace: (held: boolean) => {
      if (held && drawing.stroking()) interrupt();
      setSpaceHeld(held);
    },
    isPanning: () => !!drag.current,
    dragging,
    interrupt,
    zoomBy: (delta: number) => {
      if (document && !dragging()) setView(current => zoomAt(current, current.zoom + delta));
    },
    fit: () => {
      if (document && !dragging()) fitStage(document);
    },
    actualSize: () => {
      if (document) setView({ zoom: 1, pan: { x: 0, y: 0 } });
    },
    /** Fits the next document that comes on screen, or takes that back. */
    fitNext: (wanted: boolean) => {
      fitPending.current = wanted;
    },
    /** Pointer handlers of the stage. */
    pan: {
      onPointerDownCapture: startPan,
      onPointerMove: movePan,
      onPointerUp: endPan,
      onPointerCancel: endPan,
      onLostPointerCapture: endPan,
    },
    documentChanged,
  };
}
