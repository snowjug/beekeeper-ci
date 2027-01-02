/** `native/gen/latency.mjs`: the Rust app's stage lines read back into the speed budgets' measures. */

/** A request: its source, and the milliseconds of each stage reached after it. */
export type Request = { source: string } & Record<string, number | string>;

export type Measures = Record<
  'shown' | 'listening' | 'endOfSpeech' | 'recognition' | 'action' | 'speechToAction',
  number | null
>;

export function requests(log: string): Request[];
export function coldStart(log: string): string;
export function overLimits(log: string, speechEndMs: number): string[];
export function measures(request: Request, speechEndMs: number): Measures;
export function tables(all: Request[], speechEndMs: number): string[];
export function searches(all: Request[], speechEndMs: number, pages: number[]): string[];
export function padded(said: Buffer): { wav: Buffer; speechEndMs: number };
