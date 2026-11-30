// Dev-only stand-in for the Rust side, so the screen can be looked at in a browser
// (`npm run dev`, open http://localhost:5174/?state=…). Never part of the app build:
// api.ts only loads it when import.meta.env.DEV is true and no Tauri window is present.
import type { Answer, Help, Problem, Reading, Settings, Status } from './api';

const params = new URLSearchParams(location.search);
const state = params.get('state') || 'first';
const lang = params.get('lang') === 'hi' ? 'Hindi' : 'English';

const notLoggedIn: Problem = {
  code: 'ai_not_logged_in', action: 'log_in', what: "Your AI tool isn't logged in.",
  why: 'The app uses your own subscription, so the tool must be logged in to your account.',
  fix: 'Press Log in and finish in your browser, then press Check again. The app never sees your password.',
  help_url: 'https://astrodai.com/help/companion#ai-not-logged-in',
};
const limit: Problem = {
  code: 'ai_usage_limit', action: null, detail: 'resets 10:10pm (Asia/Calcutta)', what: "Your AI plan's limit is reached for now.",
  why: 'Claude and ChatGPT plans allow a number of messages every few hours.',
  fix: 'Wait until the time shown, or switch to your other AI if you have one.',
  help_url: 'https://astrodai.com/help/companion#ai-usage-limit',
};
const mode = state === 'free' ? 'free' : 'licensed';
const settings: Settings = { language: lang, provider: 'claude', current: 'c_6789fb743fb1d7ba', charts: [{ folder: 'c_6789fb743fb1d7ba', label: 'Me', mode }, ...(state === 'family' ? [{ folder: 'f_1', label: 'Mother', mode: 'free' as const }] : [])] };

const status = (): Status => ({
  settings: state === 'first' ? null : settings,
  mode: state === 'first' ? null : mode,
  ai: [
    { provider: 'claude', ok: true, version: '2.1.331', problem: null },
    state === 'limit' ? { provider: 'codex', ok: true, version: '0.167.0', problem: null } : { provider: 'codex', ok: false, version: '0.167.0', problem: notLoggedIn },
  ],
  obsidian_ok: state !== 'obsidian' && state !== 'noobsidian',
  obsidian_installed: state !== 'noobsidian',
  obsidian_problem: state === 'noobsidian' ? { code: 'obsidian_not_installed', action: 'get_obsidian', what: "Obsidian isn't installed.", why: 'Your readings are kept in an Obsidian vault.', fix: 'Press Install, or use the download page.', help_url: '' } : state === 'obsidian' ? { code: 'obsidian_vault_not_opened', action: 'open_in_obsidian', what: "Obsidian doesn't know about your Astrodai vault yet.", why: 'Obsidian lists only vaults it has opened before.', fix: "Press Open in Obsidian once. After that it appears in Obsidian's vault list.", help_url: '' } : null,
  vault: '~/Documents/Astrodai/c_6789fb743fb1d7ba/vault',
  births: state === 'free' ? { c_6789fb743fb1d7ba: { name: 'Me', date: '1994-05-14', time: '09:30', town: 'Pune, India' } } : {},
  detected_vaults: [{ name: 'Personal Vault', path: '~/Documents/Obsidian/Personal', open: true }],
  default_new_vault: '~/Documents/Astrodai/Vault',
});

const answer: Answer = {
  text: '## In short\nYou are in a **Venus** period with a **Saturn** sub-period, running until 3 November 2027.\n\n## What this looks like in your life\nSteady, slow building. Effort now compounds rather than pays at once.\n\n## Timing\n- Next sub-period: *Mercury*, from 3 November 2027',
  usage: { input_tokens: 13102, output_tokens: 874, cached_input_tokens: 22163, cost_usd: 0.13 },
  saved: '~/Documents/Astrodai/c_6789fb743fb1d7ba/vault/Readings/2026-11-25 which-period-am-i-in.md',
  incomplete: false,
  problem: null,
};

const readings: Reading[] = [
  { file: '2026-11-25 which-period-am-i-in.md', text: '---\nquestion: "Which period am I in?"\n---\n\n## Which period am I in?\n\n' + answer.text },
  { file: '2026-11-24 what-kind-of-work-suits-me.md', text: '---\n---\n\n## What kind of work suits me?\n\nWork that rewards patience.' },
];

let installListener: ((t: 'claude' | 'codex' | 'obsidian', l: string) => void) | null = null;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export const preview = {
  status: async () => status(),
  continueFree: async () => settings,
  importFile: async () => settings,
  addPerson: async () => settings,
  updateBirth: async () => settings,
  switchChart: async (folder: string) => { settings.current = folder; return settings; },
  renameChart: async (folder: string, label: string) => { const c = settings.charts.find((x) => x.folder === folder); if (c) c.label = label; return settings; },
  removeChart: async (folder: string) => { settings.charts = settings.charts.filter((x) => x.folder !== folder); if (settings.current === folder) settings.current = settings.charts[0].folder; return settings; },
  setLanguage: async (l: string) => { settings.language = l; return settings; },
  setProvider: async () => {},
  installRecipe: async (tool: string) => (tool === 'obsidian' ? 'Download Obsidian from its official GitHub releases, check its signature, put it in Applications' : 'curl -fsSL https://claude.ai/install.sh | bash'),
  installTool: async () => { for (const l of ['Finding the latest Obsidian release…', 'Downloading …', '45.0%', "Checking Obsidian's signature…"]) { installListener?.('obsidian', l); await wait(400); } return { ok: false, exit_code: 4, cancelled: false, timed_out: false, not_started: false, tail: ["This copy isn't signed by Obsidian."] }; },
  stopInstall: async () => {},
  onInstall: async (fn: (t: 'claude' | 'codex' | 'obsidian', l: string) => void) => { installListener = fn; return () => {}; },
  ask: async (): Promise<Answer> => { await wait(600); return state === 'limit' ? { text: 'In short: you are in a Venus', usage: null, saved: '…', incomplete: true, problem: limit } : answer; },
  fix: async () => null,
  stop: async () => {},
  syncCharts: async () => (state === 'synced' ? [{ kind: 'added', folder: 'c_b', label: 'Mother' }, { kind: 'corrected', folder: 'c_a', label: 'Me', version: 'v2' }] : []),
  addLifeNote: async (t: string) => ['2026-11-01: Changed jobs in March 2025', `2026-11-26: ${t}`],
  home: async () => (state === 'free' || state === 'first' ? null : {
    today: { date: '2026-11-26', main: { lords: ['Ve'], start: '2011-11-03 10:48', end: '2031-11-03 13:58' }, sub: { lords: ['Ve', 'Sa'], start: '2024-09-02 19:53', end: '2027-11-03 13:13' }, smaller: { lords: ['Ve', 'Sa', 'Ma'], start: '2026-10-04 14:01', end: '2026-12-09 22:57' }, days_into_sub: 815, days_left_in_sub: 342, starting_soon: [], next_sub: { lords: ['Ve', 'Me'], start: '2027-11-03 13:13', end: '2030-09-03 00:00' } },
    note: '',
    mains: [['Me', '1987-11-03', '2004-11-02'], ['Ke', '2004-11-02', '2011-11-03'], ['Ve', '2011-11-03', '2031-11-03'], ['Su', '2031-11-03', '2037-11-03'], ['Mo', '2037-11-03', '2047-11-03'], ['Ma', '2047-11-03', '2054-11-03'], ['Ra', '2054-11-03', '2072-11-03']].map(([l, s, e]) => ({ lords: [l], start: s + ' 00:00', end: e + ' 00:00' })),
    subs: [['Ve', '2011-11-03', '2015-03-04'], ['Su', '2015-03-04', '2016-03-03'], ['Mo', '2016-03-03', '2017-11-02'], ['Ma', '2017-11-02', '2019-01-02'], ['Ra', '2019-01-02', '2022-01-02'], ['Ju', '2022-01-02', '2024-09-02'], ['Sa', '2024-09-02', '2027-11-03'], ['Me', '2027-11-03', '2030-09-03'], ['Ke', '2030-09-03', '2031-11-03']].map(([l, s, e]) => ({ lords: ['Ve', l], start: s + ' 00:00', end: e + ' 00:00' })),
  }),
  commands: async () => ({ shortcuts: [{ name: 'menu', description: 'what you can ask, grouped' }, { name: 'career', description: 'work, direction, standing' }, { name: 'period', description: 'the period running now and what it is doing' }, { name: 'year', description: 'the year ahead from the annual chart' }], skills: [{ name: 'humanizer', description: 'Remove signs of AI-generated writing from text.' }, { name: 'grill-me', description: 'Interview me relentlessly about a plan until we reach a shared understanding.' }] }),
  saveShare: async (n: string) => `~/Documents/Astrodai/Shared/${n}.png`,
  reveal: async () => {},
  diagnostics: async () => 'Astrodai Companion diagnostics\napp 0.1.0 · macos',
  lifeNotes: async () => (state === 'licensed' ? ['2026-11-01: Changed jobs in March 2025'] : []),
  readings: async () => readings,
  obsidianUrl: async () => 'obsidian://open?path=x',
  openObsidian: async () => {},
  setObsidianVault: async (p: string | null) => { settings.vault_path = p; return settings; },
  pickObsidianFolder: async () => '~/Documents/Obsidian/Personal',
  diyList: async () => [],
  diySave: async () => [],
  diyRemove: async () => [],
  diyFolder: async () => '~/Documents/Astrodai/diy',
  help: async (): Promise<Help> => ({ prompt: 'help', claude: 'https://claude.ai/new?q=help', chatgpt: 'https://chatgpt.com/?q=help' }),
  onProgress: async () => () => {},
  open: async (url: string) => { console.log('open', url); },
};
