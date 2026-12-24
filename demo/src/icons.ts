/** Icons on the 16 px grid of the editor's icon set. */
const svg = (body: string) =>
  `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
export const ICONS = {
  play: svg('<path d="M4.5 3v10l8-5z" fill="currentColor"/>'),
  pause: svg('<path d="M5 3v10M11 3v10" stroke-width="2.4"/>'),
  sound: svg('<path d="M2.5 6v4h2.6L8.5 13V3L5.1 6zM11 5.5a3.5 3.5 0 0 1 0 5M12.8 3.5a6.2 6.2 0 0 1 0 9"/>'),
  muted: svg('<path d="M2.5 6v4h2.6L8.5 13V3L5.1 6zM11 6l3.5 4M14.5 6L11 10"/>'),
  menu: svg('<path d="M2.5 4.500h11M2.5 8h11M2.5 11.500h11"/>'),
  close: svg('<path d="M4 4l8 8M12 4l-8 8"/>'),
  left: svg('<path d="M10 3L5 8l5 5"/>'),
  right: svg('<path d="M6 3l5 5-5 5"/>'),
  up: svg('<path d="M8 13V3.5M3.5 8L8 3.5 12.500 8"/>'),
  brush: svg(
    '<path d="M13.500 2.500L7.500 9M7.500 9c-1.500-.6-3 .2-3.300 1.700-.2 1.200-.8 2-1.700 2.500 2.600.7 5.200.2 5.900-1.700.4-1-.1-2-.9-2.500z"/>',
  ),
};
