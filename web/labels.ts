import type { AssetType, Perspective, PixelStyle, TagDirection } from './core/types';
import { msg } from './i18n';

// The labels are source texts for t().

export const ASSET_TYPES: Record<AssetType, string> = {
  character: msg('Charakter'),
  item: 'Item',
  prop: 'Prop',
  ui: msg('UI-Icon'),
  tileset: 'Tileset',
};
export const TAG_DIRECTIONS: Record<TagDirection, string> = {
  forward: msg('Vorwärts'),
  reverse: msg('Rückwärts'),
  pingpong: 'Ping-Pong',
};
export const PERSPECTIVES: Record<Perspective, string> = {
  side: msg('Seitenansicht'),
  front: msg('Frontansicht'),
  'top-down': msg('Draufsicht'),
  'three-quarter': msg('Dreiviertelansicht'),
  isometric: msg('Isometrisch'),
};
/** Style profiles go by the same name in every language. */
export const STYLE_PRESETS: PixelStyle[] = ['1-bit', 'game-boy', '8-bit', '16-bit'];
