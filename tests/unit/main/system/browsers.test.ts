import { describe, expect, it, vi } from 'vitest';
import { silentLogger } from '@shared/logger';
import { createBrowserOpener, type BrowserOpenerDeps } from '@main/system/browsers';

const ENV = {
  SystemRoot: 'C:\\Windows',
  ProgramFiles: 'C:\\Program Files',
  'ProgramFiles(x86)': 'C:\\Program Files (x86)',
  LOCALAPPDATA: 'C:\\Users\\me\\AppData\\Local',
};
const BRAVE = 'C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe';

/** A PC with these programs on it, and these values in the App Paths of the registry. */
function pc(
  files: readonly string[],
  registry: Readonly<Record<string, string>> = {},
  overrides: Partial<BrowserOpenerDeps> = {},
) {
  const spawnDetached = vi.fn(() => Promise.resolve());
  const exec = vi.fn((_file: string, args: readonly string[]) => {
    const value = registry[args[1] ?? ''];
    return value === undefined
      ? Promise.reject(new Error('The system was unable to find the specified registry key'))
      : Promise.resolve({
          stdout: `\r\n${args[1] ?? ''}\r\n    (Standard)    REG_SZ    ${value}\r\n`,
          stderr: '',
        });
  });
  const opener = createBrowserOpener({
    logger: silentLogger,
    platform: 'win32',
    env: ENV,
    exists: (path) => Promise.resolve(files.includes(path)),
    exec,
    spawnDetached,
    ...overrides,
  });
  return { opener, spawnDetached, exec };
}

const key = (hive: string, exe: string): string =>
  `${hive}\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\${exe}`;

describe('a browser that is named', () => {
  it.each([
    ['brave', BRAVE],
    ['chrome', 'C:\\Users\\me\\AppData\\Local\\Google\\Chrome\\Application\\chrome.exe'],
    ['edge', 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'],
    ['firefox', 'C:\\Program Files\\Mozilla Firefox\\firefox.exe'],
  ] as const)('%s is started from where it is installed, with the address', async (name, file) => {
    const { opener, spawnDetached } = pc([file]);
    await expect(opener.open(name, 'https://www.youtube.com/')).resolves.toBe(true);
    expect(spawnDetached).toHaveBeenCalledExactlyOnceWith(file, ['https://www.youtube.com/']);
  });

  it('is found by the registry when it was installed elsewhere, its own program only', async () => {
    const elsewhere = 'D:\\Apps\\Brave\\brave.exe';
    const found = pc([elsewhere], { [key('HKCU', 'brave.exe')]: `"${elsewhere}"` });
    await expect(found.opener.open('brave', 'https://a.example/')).resolves.toBe(true);
    expect(found.spawnDetached).toHaveBeenCalledWith(elsewhere, ['https://a.example/']);

    const other = 'D:\\Apps\\other.exe';
    const wrong = pc([other], { [key('HKLM', 'brave.exe')]: other });
    await expect(wrong.opener.open('brave', 'https://a.example/')).resolves.toBe(false);
    expect(wrong.spawnDetached).not.toHaveBeenCalled();
  });

  it('expands the variables of a REG_EXPAND_SZ value', async () => {
    const program = 'C:\\Users\\me\\AppData\\Local\\CustomBrowser\\brave.exe';
    const exec = () =>
      Promise.resolve({
        stdout:
          '\r\n    (Default)    REG_EXPAND_SZ    %localappdata%\\CustomBrowser\\brave.exe\r\n',
        stderr: '',
      });
    const { opener, spawnDetached } = pc([program], {}, { exec });
    await expect(opener.open('brave', 'https://a.example/')).resolves.toBe(true);
    expect(spawnDetached).toHaveBeenCalledWith(program, ['https://a.example/']);
  });

  it('starts nothing once the request was stopped, or the last look said no, while it was looked for', async () => {
    let found: (there: boolean) => void = () => undefined;
    const exists = () => new Promise<boolean>((resolve) => (found = resolve));
    const { opener, spawnDetached } = pc([], {}, { exists });
    const stop = new AbortController();
    const opening = opener.open('brave', 'https://a.example/', { signal: stop.signal });
    stop.abort();
    found(true);
    await expect(opening).resolves.toBe(false);

    const said = new Error('Read-only mode is on.');
    const vetoed = opener.open('brave', 'https://a.example/', {
      lastLook: () => {
        throw said;
      },
    });
    found(true);
    await expect(vetoed).rejects.toBe(said);
    expect(spawnDetached).not.toHaveBeenCalled();
  });

  it('says so when it is not installed, cannot start, or this is no Windows PC', async () => {
    const none = pc([]);
    await expect(none.opener.open('brave', 'https://a.example/')).resolves.toBe(false);
    expect(none.spawnDetached).not.toHaveBeenCalled();

    const broken = pc([BRAVE], {}, { spawnDetached: () => Promise.reject(new Error('denied')) });
    await expect(broken.opener.open('brave', 'https://a.example/')).resolves.toBe(false);

    const linux = pc([BRAVE], {}, { platform: 'linux' });
    await expect(linux.opener.open('brave', 'https://a.example/')).resolves.toBe(false);
    expect(linux.spawnDetached).not.toHaveBeenCalled();
  });
});
