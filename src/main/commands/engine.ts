import { failureForLog } from '@shared/failure';
import { silentLogger } from '@shared/logger';
import type { Logger } from '@shared/logger';
import { keepsSaid } from './lib/thisPc';
import { normalizeInput, readExactly } from './text';
import type { AnyCommandModule, NormalizedInput, ParseContext, ParsedIntent } from './types';

export interface CommandEngineOptions {
  modules: readonly AnyCommandModule[];
  /** Matches scoring below this are ignored. Default 0.5. */
  minScore?: number;
  /** Receives matchers that threw. Default: silent. */
  logger?: Logger;
}

export interface CommandEngine {
  readonly modules: readonly AnyCommandModule[];
  /** Picks the best command for `text`, or null when nothing matches (use the AI/web fallback). */
  parse(text: string, ctx: ParseContext): ParsedIntent | null;
}

const SCORE_EPSILON = 1e-9;
/** A score from which a command is sure of the words. */
const SURE_SCORE = 0.9;
/** Greetings before a request ("hey there, open chrome"), and "now" after it ("take a screenshot now"): read without them when no command is sure with them. */
const GREETING = /^\s*(?:(?:hey|hi|hello|yo|alright|all right)(?:\s+there)?[\s,]+)+/i;
const NOW = /\s+now$/;

/** The words without greetings before them and "now" after them, however one hides another ("alright, hey beekeeper, stop it, now"). */
export function plainRequest(words: string): string {
  let text = normalizeInput(words.replace(GREETING, '')).text;
  for (let pass = 0; pass < 3; pass += 1) {
    const next = normalizeInput(text.replace(GREETING, '').replace(NOW, '')).text;
    if (next === text) break;
    text = next;
  }
  return text;
}

/** The words without the greetings before them, as read and as written ("Hey Beekeeper, alright, Rename my files" as "Rename my files"); `input` itself when nothing is taken off. */
function ungreeted(input: NormalizedInput): NormalizedInput {
  // Off the words as said first: normalizing "hey, thank you" leaves only the greeting.
  const said = input.raw.replace(GREETING, '');
  let text = normalizeInput(said).text;
  for (let pass = 0; pass < 3; pass += 1) {
    // Normalized again each time: what a greeting or a wake phrase hid ("please beekeeper, …", "hey, said …") is read as at the start.
    const next = normalizeInput(text.replace(GREETING, '')).text;
    if (next === text) break;
    text = next;
  }
  if (text === input.text) return input;
  // As written from the first word that is read the same, so that what a command takes from them keeps its capitals.
  const start = [...said.matchAll(/\S+/g)]
    .slice(0, 16)
    .find((word) => normalizeInput(said.slice(word.index)).text === text);
  const raw = start === undefined ? said : said.slice(start.index);
  return { raw, text, tokens: text === '' ? [] : text.split(' ') };
}

function beats(
  candidate: { module: AnyCommandModule; score: number },
  best: { module: AnyCommandModule; score: number },
): boolean {
  if (Math.abs(candidate.score - best.score) > SCORE_EPSILON) return candidate.score > best.score;
  const candidatePriority = candidate.module.priority ?? 0;
  const bestPriority = best.module.priority ?? 0;
  if (candidatePriority !== bestPriority) return candidatePriority > bestPriority;
  return candidate.module.number < best.module.number;
}

/**
 * Runs every command's matcher and keeps the highest score. Ties go to the higher `priority`,
 * then to the lower command number. A matcher that throws is skipped, never fatal.
 */
export function createCommandEngine(options: CommandEngineOptions): CommandEngine {
  const { modules, minScore = 0.5, logger = silentLogger } = options;

  /** The command whose question waits for words, or none. */
  const asking = (ctx: ParseContext): AnyCommandModule | undefined => {
    const turn = ctx.turns[ctx.turns.length - 1];
    return turn?.context?.['awaiting'] === undefined
      ? undefined
      : modules.find((module) => module.id === turn.commandId);
  };

  return {
    modules,
    parse(text, ctx) {
      const input = normalizeInput(text);
      // Words that are only politeness ("okay", "thank you") are no command, but they may be the words that a command asked for: it alone is given them.
      const answering =
        input.text.length === 0 && input.raw.trim() !== '' ? asking(ctx) : undefined;
      if (input.text.length === 0 && answering === undefined) return null;
      // A search of the user's own things on this PC is never taken by a command that sends words out of it.
      const local = ctx.keepWords === true || keepsSaid(input.raw);

      const read = (words: NormalizedInput, only = answering) =>
        readExactly(ctx.heard === true, () => {
          let found: { module: AnyCommandModule; score: number; slots: unknown } | null = null;
          for (const module of only === undefined ? modules : [only]) {
            if (local && module.sendsWords === true) continue;
            try {
              const match = module.match(words, ctx);
              if (!match || !(match.score >= minScore)) continue;
              const candidate = { module, score: Math.min(1, match.score), slots: match.slots };
              if (found === null || beats(candidate, found)) found = candidate;
            } catch (error) {
              logger.warn(`Command "${module.id}" failed to match:`, failureForLog(error));
            }
          }
          return found;
        });
      let best = read(input);
      let used = input;
      if (best === null || best.score < SURE_SCORE) {
        // What a greeting was said before is read as if said without it: "hey, remind me the code is 48291" asks when, and keeps its words.
        const base = ungreeted(input);
        // Only politeness is left ("hey, thank you"): it is the answer of the command that asked, as without the greeting.
        const waiting = base.text === '' ? asking(ctx) : undefined;
        if (base !== input && (base.text !== '' || waiting !== undefined)) {
          const again = read(base, waiting ?? answering);
          // On a tie the words without the greeting are taken: an answer ("hey, buy milk") is saved without it.
          if (again !== null && (best === null || !beats(best, again)))
            [best, used] = [again, base];
        }
        // "now" is read off only if that is not enough, and then only to be sure or to answer a question ("five now"): a note keeps its "now".
        const bare = base.text.replace(NOW, '');
        if ((best === null || best.score < SURE_SCORE) && bare !== base.text && bare !== '') {
          const plain = { ...normalizeInput(bare), raw: base.raw };
          const again = read(plain);
          const answers = best === null && again?.module === asking(ctx);
          if (again !== null && (again.score >= SURE_SCORE || answers))
            [best, used] = [again, plain];
        }
      }
      return best === null
        ? null
        : { command: best.module, slots: best.slots, score: best.score, input: used };
    },
  };
}
