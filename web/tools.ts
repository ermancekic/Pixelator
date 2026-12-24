import { msg } from './i18n';
import type { Tool } from './view-helpers';

export const TOOLS: { id: Tool; label: string; key: string; icon: string }[] = [
  { id: 'pencil', label: msg('Stift'), key: 'P', icon: 'pencil' },
  { id: 'eraser', label: msg('Radierer'), key: 'E', icon: 'eraser' },
  { id: 'shade', label: msg('Schattieren'), key: 'S', icon: 'shade' },
  { id: 'fill', label: msg('Füllen'), key: 'G', icon: 'fill' },
  { id: 'eyedropper', label: msg('Pipette'), key: 'I', icon: 'dropper' },
  { id: 'line', label: msg('Linie'), key: 'L', icon: 'line' },
  { id: 'rect', label: msg('Rechteck'), key: 'R', icon: 'rect' },
  { id: 'ellipse', label: 'Ellipse', key: 'O', icon: 'ellipse' },
  { id: 'polygon', label: 'Polygon', key: 'U', icon: 'polygon' },
  { id: 'selection', label: msg('Auswahl'), key: 'V', icon: 'selection' },
  { id: 'lasso', label: 'Lasso', key: 'Q', icon: 'lasso' },
  { id: 'wand', label: msg('Zauberstab'), key: 'W', icon: 'wand' },
  { id: 'tile', label: msg('Kachel wählen'), key: 'T', icon: 'tile' },
  { id: 'move', label: msg('Verschieben'), key: 'M', icon: 'move' },
  { id: 'pan', label: msg('Ansicht verschieben'), key: 'H', icon: 'hand' },
];
/** The tool's name as source text for t(). */
export const toolLabel = (tool: Tool) => TOOLS.find(item => item.id === tool)!.label;

export const BRUSH_TOOLS: Tool[] = ['pencil', 'eraser', 'shade'];
export const PATTERN_TOOLS: Tool[] = ['pencil', 'line', 'rect', 'ellipse', 'polygon', 'fill'];
export const MIRROR_TOOLS: Tool[] = ['pencil', 'eraser', 'shade', 'line', 'rect', 'ellipse', 'polygon'];
export const SELECT_TOOLS: Tool[] = ['selection', 'lasso', 'wand'];
/** Tools whose pointer positions may leave the canvas in seamless mode; their strokes and shapes wrap to the other side. */
export const WRAP_TOOLS = MIRROR_TOOLS;
export const MAX_BRUSH = 16;
