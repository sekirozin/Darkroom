import { invoke } from '@tauri-apps/api/core';
import type { Place } from './actions.ts';
import type { Mode } from './ring.ts';

export interface AppEntry {
  id: string;
  name: string;
  icon: string | null;
}

export interface LabEntry {
  id: string;
  name: string;
  available: boolean;
}

export interface AppsMenu {
  ring: AppEntry[];
  lab: LabEntry[];
}

export interface Opened {
  mode: Mode;
  place: { kind: Place; name: string; drive: string | null };
  tools: string[] | null;
  apps: AppsMenu | null;
}

export interface Drive {
  letter: string;
  label: string;
  kind: 'local' | 'removable' | 'network';
  total: number;
  free: number;
}

export interface Volume {
  level: number;
  muted: boolean;
}

export interface Config {
  hotkeyTools: string;
  hotkeyApps: string;
  menus: Partial<Record<Place, string[]>>;
  pinned: string[];
  hidden: string[];
  autostart: boolean;
}

export const api = {
  runTool: (id: string, arg?: string) => invoke<void>('run_tool', { id, arg }),
  launchApp: (id: string) => invoke<void>('launch_app', { id }),
  closeMenu: () => invoke<void>('close_menu'),
  backdrop: () => invoke<ArrayBuffer>('backdrop'),
  appsMenu: () => invoke<AppsMenu>('apps_menu'),
  installedApps: () => invoke<{ id: string; name: string }[]>('installed_apps'),
  appEntries: (ids: string[]) => invoke<AppEntry[]>('app_entries', { ids }),
  volume: (level?: number, muted?: boolean) => invoke<Volume>('volume', { level, muted }),
  listDrives: () => invoke<Drive[]>('list_drives'),
  getConfig: () => invoke<Config>('get_config'),
  hotkeyProblem: () => invoke<string | null>('hotkey_problem'),
  saveConfig: (config: Config) => invoke<void>('save_config', { config }),
  pauseHotkeys: (paused: boolean) => invoke<void>('pause_hotkeys', { paused }),
  openSettings: () => invoke<void>('open_settings'),
};
