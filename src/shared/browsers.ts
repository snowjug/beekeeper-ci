/** The browsers that a request may name. */
export type BrowserId = 'brave' | 'chrome' | 'edge' | 'firefox';

export const BROWSER_TITLES: Readonly<Record<BrowserId, string>> = {
  brave: 'Brave',
  chrome: 'Chrome',
  edge: 'Edge',
  firefox: 'Firefox',
};
