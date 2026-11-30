// Typed calls into the Rust side (src-tauri/src/main.rs). One place, so screens never guess names.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { openUrl, revealItemInDir } from '@tauri-apps/plugin-opener';

export type Provider = 'claude' | 'codex';
export type Mode = 'free' | 'licensed';
export type Tool = 'claude' | 'codex' | 'obsidian';
export interface InstallOutcome { ok: boolean; exit_code: number | null; cancelled: boolean; timed_out: boolean; not_started: boolean; tail: string[] }
export type Action = 'log_in' | 'update' | 'install' | 'get_obsidian' | 'open_in_obsidian';
export interface Problem { code: string; action: Action | null; detail?: string | null; what: string; why: string; fix: string; help_url: string }
export interface Chart { folder: string; label: string; mode: Mode }
export interface Settings { language: string; provider: Provider; current: string; charts: Chart[]; vault_path?: string | null }
export interface AiCheck { provider: Provider; ok: boolean; version: string | null; problem: Problem | null }
export interface DetectedVault { name: string; path: string; open: boolean }
export interface Status { settings: Settings | null; mode: Mode | null; births?: Record<string, Birth>; ai: AiCheck[]; obsidian_ok: boolean; obsidian_installed: boolean; obsidian_problem: Problem | null; vault: string; detected_vaults?: DetectedVault[]; default_new_vault?: string }
export interface Usage { input_tokens: number; output_tokens: number; cached_input_tokens: number; cost_usd: number | null }
export interface Answer { text: string | null; usage: Usage | null; saved: string | null; incomplete: boolean; problem: Problem | null }
export interface Reading { file: string; text: string }
export type Change = { kind: 'added' | 'corrected'; folder: string; label: string; version?: string };
export interface Period { lords: string[]; start: string; end: string }
export interface Today { date: string; main: Period | null; sub: Period | null; smaller: Period | null; days_into_sub: number | null; days_left_in_sub: number | null; starting_soon: Period[]; next_sub: Period | null }
export interface Home { today: Today; note: string; mains: Period[]; subs: Period[] }
export interface Command { name: string; description: string }
export interface Commands { shortcuts: Command[]; skills: Command[] }
export interface Birth { name: string; date: string; time: string; town: string }
export interface Help { prompt: string; claude: string; chatgpt: string }
export interface DiyWidget { file: string; title: string; html: string }

/** Rust returns Problem as the error of a failed command. */
export const isProblem = (e: unknown): e is Problem => !!e && typeof e === 'object' && 'code' in e && 'fix' in e;

const tauri = {
  status: () => invoke<Status>('status'),
  continueFree: (language: string, provider: Provider, birth: Birth) => invoke<Settings>('continue_free', { language, provider, birth }),
  addPerson: (birth: Birth) => invoke<Settings>('add_person', { birth }),
  updateBirth: (folder: string, birth: Birth) => invoke<Settings>('update_birth', { folder, birth }),
  switchChart: (folder: string) => invoke<Settings>('switch_chart', { folder }),
  renameChart: (folder: string, label: string) => invoke<Settings>('rename_chart', { folder, label }),
  removeChart: (folder: string) => invoke<Settings>('remove_chart', { folder }),
  setLanguage: (language: string) => invoke<Settings>('set_language', { language }),
  importFile: (data: string, language: string, provider: Provider, upgradeFrom?: string) => invoke<Settings>('import_file', { data, language, provider, upgradeFrom }),
  setProvider: (provider: Provider) => invoke<void>('set_provider', { provider }),
  installRecipe: (tool: Tool) => invoke<string>('install_recipe', { tool }),
  installTool: (tool: Tool) => invoke<InstallOutcome>('install_tool', { tool }),
  stopInstall: () => invoke<void>('stop_install'),
  onInstall: (fn: (tool: Tool, line: string) => void): Promise<UnlistenFn> => listen<{ tool: Tool; line: string }>('install', (e) => fn(e.payload.tool, e.payload.line)),
  ask: (question: string) => invoke<Answer>('ask', { question }),
  fix: (provider: Provider | null, action: Action) => invoke<string | null>('fix', { provider, action }),
  stop: () => invoke<void>('stop'),
  syncCharts: (force: boolean) => invoke<Change[]>('sync_charts', { force }),
  addLifeNote: (text: string) => invoke<string[]>('add_life_note', { text }),
  lifeNotes: () => invoke<string[]>('life_notes'),
  home: () => invoke<Home | null>('home_screen'),
  commands: () => invoke<Commands>('commands'),
  diagnostics: () => invoke<string>('diagnostics'),
  saveShare: (name: string, pngBase64: string) => invoke<string>('save_share', { name, pngBase64 }),
  reveal: (path: string) => revealItemInDir(path),
  readings: () => invoke<Reading[]>('readings'),
  obsidianUrl: () => invoke<string | null>('obsidian_url'),
  openObsidian: () => invoke<void>('open_obsidian'),
  setObsidianVault: (path: string | null, create: boolean) => invoke<Settings>('set_obsidian_vault', { path, create }),
  pickObsidianFolder: () => invoke<string | null>('pick_obsidian_folder'),
  diyList: () => invoke<DiyWidget[]>('diy_list'),
  diySave: (name: string, html: string) => invoke<DiyWidget[]>('diy_save', { name, html }),
  diyRemove: (file: string) => invoke<DiyWidget[]>('diy_remove', { file }),
  diyFolder: () => invoke<string>('diy_folder'),
  help: (code: string, step: string) => invoke<Help>('help', { code, step }),
  onProgress: (fn: (text: string) => void): Promise<UnlistenFn> => listen<{ kind: string; text: string }>('answer', (e) => fn(e.payload.text)),
  open: (url: string) => openUrl(url),
};

// In `npm run dev` outside the app window, use stand-in data (src/preview.ts). Stripped from builds.
const inApp = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const api: typeof tauri = import.meta.env.DEV && !inApp ? ((await import('./preview')).preview as unknown as typeof tauri) : tauri;

/** A picked file as base64 (PDF or .md), for import_file. */
export async function fileBase64(f: File): Promise<string> {
  const bytes = new Uint8Array(await f.arrayBuffer());
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}
