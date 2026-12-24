/**
 * An address in a browser that was named ("open youtube in brave"). Windows has no way to ask a browser by its name for an
 * address, so the browser's own program is started, with the address as its one argument.
 */
import { win32 } from 'node:path';
import type { BrowserId } from '@shared/browsers';
import { failureForLog } from '@shared/failure';
import type { Logger } from '@shared/logger';
import type { OpenInOptions } from '../commands/types';
import {
  defaultExecFile,
  defaultSpawnDetached,
  getEnv,
  windowsHome,
  type ExecFileFn,
  type SpawnDetachedFn,
} from './exec';

/** Each browser's program, and the folder that its installer puts it in under Program Files or the user's own apps. */
const PROGRAMS: Readonly<Record<BrowserId, { exe: string; folder: string }>> = {
  brave: { exe: 'brave.exe', folder: 'BraveSoftware\\Brave-Browser\\Application' },
  chrome: { exe: 'chrome.exe', folder: 'Google\\Chrome\\Application' },
  edge: { exe: 'msedge.exe', folder: 'Microsoft\\Edge\\Application' },
  firefox: { exe: 'firefox.exe', folder: 'Mozilla Firefox' },
};

const INSTALL_ROOTS = ['ProgramFiles', 'ProgramFiles(x86)', 'LOCALAPPDATA'] as const;
/** Where Windows lists programs by their names, those installed in folders of their own included. */
const APP_PATHS = 'SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths';

export interface BrowserOpenerDeps {
  logger: Logger;
  exists: (path: string) => Promise<boolean>;
  platform?: NodeJS.Platform;
  env?: NodeJS.ProcessEnv;
  exec?: ExecFileFn;
  spawnDetached?: SpawnDetachedFn;
}

export interface BrowserOpener {
  /**
   * False when that browser is not on this PC or did not start. `url` must be an http(s) address. A stop, or a no of the
   * last look, that came while the browser was looked for starts nothing.
   */
  open: (browser: BrowserId, url: string, options?: OpenInOptions) => Promise<boolean>;
}

export function createBrowserOpener(deps: BrowserOpenerDeps): BrowserOpener {
  const platform = deps.platform ?? process.platform;
  const env = deps.env ?? process.env;
  const exec = deps.exec ?? defaultExecFile;
  const spawnDetached = deps.spawnDetached ?? defaultSpawnDetached;

  async function registered(hive: 'HKCU' | 'HKLM', exe: string): Promise<string | null> {
    try {
      const reg = win32.join(windowsHome(env), 'System32', 'reg.exe');
      const { stdout } = await exec(reg, ['query', `${hive}\\${APP_PATHS}\\${exe}`, '/ve'], {
        timeout: 5000,
      });
      // The name of the value is in the language of Windows: the type is what is looked for.
      const found = /\sREG(_EXPAND)?_SZ\s+(.+?)\s*$/m.exec(stdout);
      const value = found?.[2]?.replace(/^"(.*)"$/, '$1');
      if (value === undefined) return null;
      // REG_EXPAND_SZ keeps variables, "%LOCALAPPDATA%\…"; one that is not set stays, and is no path.
      return found?.[1] === undefined
        ? value
        : value.replace(/%([^%]+)%/g, (whole, name: string) => getEnv(env, name) ?? whole);
    } catch {
      return null; // reg.exe ends with 1 where there is no such key.
    }
  }

  async function find(browser: BrowserId): Promise<string | null> {
    const { exe, folder } = PROGRAMS[browser];
    for (const name of INSTALL_ROOTS) {
      const root = getEnv(env, name);
      if (root === undefined || root === '') continue;
      const program = win32.join(root, folder, exe);
      if (await deps.exists(program)) return program;
    }
    for (const hive of ['HKCU', 'HKLM'] as const) {
      const program = await registered(hive, exe);
      // Only the program that was asked for is started, whatever the key says.
      if (program === null || win32.basename(program).toLowerCase() !== exe) continue;
      if (win32.isAbsolute(program) && (await deps.exists(program))) return program;
    }
    return null;
  }

  return {
    async open(browser, url, { signal, lastLook } = {}) {
      if (platform !== 'win32') return false;
      const program = await find(browser);
      if (program === null) return false;
      // Asked first: what it throws (read-only mode switched on meanwhile, which may also have ended the signal) is the caller's to hear.
      lastLook?.(false);
      if (signal?.aborted === true) return false;
      try {
        await spawnDetached(program, [url]);
        return true;
      } catch (error) {
        deps.logger.warn('A browser could not be started:', failureForLog(error));
        return false;
      }
    },
  };
}
