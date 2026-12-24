import { useEffect, useState } from 'react';
import { setActiveLanguage } from '../i18n';
import { loadSettings, saveSettings } from '../settings';
import type { Settings } from '../settings';

export type ViewSetting = Exclude<keyof Settings, 'language'>;

/** The interface preferences of this browser. Everything rendered after this hook speaks the chosen language. */
export function useSettings() {
  const [settings, setSettings] = useState<Settings>(loadSettings);
  setActiveLanguage(settings.language);
  useEffect(() => saveSettings(settings), [settings]);
  const toggle = (key: ViewSetting) => setSettings(current => ({ ...current, [key]: !current[key] }));
  return { settings, setSettings, toggle };
}
