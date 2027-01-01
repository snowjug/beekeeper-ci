/** The browsers that a request may name. */
export const BROWSER_IDS = ['brave', 'chrome', 'edge', 'firefox'] as const;
export type BrowserId = (typeof BROWSER_IDS)[number];

export const BROWSER_TITLES: Readonly<Record<BrowserId, string>> = {
  brave: 'Brave',
  chrome: 'Chrome',
  edge: 'Edge',
  firefox: 'Firefox',
};
