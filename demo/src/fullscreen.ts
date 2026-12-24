/**
 * For a scene that takes the whole screen of a phone. Safari on iOS zooms in on fast taps even where touch-action
 * forbids it, and because the scene takes every gesture, nobody could zoom out again. Returns how to give the screen back.
 */
export function takeScreen(scene: HTMLElement): () => void {
  // The style sheet asks the same: elsewhere the scenes stay in their place on the page.
  if (!matchMedia('(pointer: coarse)').matches) return () => {};
  const held = new AbortController();
  const { signal } = held;
  scene.addEventListener(
    'touchstart',
    event => {
      // Buttons need the click that follows.
      if (event.cancelable && !(event.target as Element).closest('button')) event.preventDefault();
    },
    { passive: false, signal },
  );
  // On a page that is zoomed in already, the scene shrinks into the part that is visible.
  const view = visualViewport;
  const fit = () => {
    if (!view) return;
    const { scale, offsetLeft, offsetTop } = view;
    scene.style.transform = scale > 1.01 ? `translate(${offsetLeft}px, ${offsetTop}px) scale(${1 / scale})` : '';
  };
  for (const type of ['resize', 'scroll']) view?.addEventListener(type, fit, { signal });
  fit();
  return () => {
    held.abort();
    scene.style.transform = '';
  };
}
