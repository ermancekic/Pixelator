/** Keeps something open while the page is in view. `open` returns what closes it; the result ends it for good. */
export function whileVisible(open: () => () => void): () => void {
  let close: (() => void) | null = null;
  const end = () => {
    close?.();
    close = null;
  };
  const update = () => {
    if (document.hidden) end();
    else close ??= open();
  };
  update();
  document.addEventListener('visibilitychange', update);
  return () => {
    document.removeEventListener('visibilitychange', update);
    end();
  };
}
