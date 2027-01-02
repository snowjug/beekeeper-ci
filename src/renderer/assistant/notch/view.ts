/**
 * What the glass shows of the bar (`beekeeper_notch::view::Voice`), made from the page's state: the latest card as a
 * title, a detail, plain text, rows and buttons.
 */
import type { Card, CardAction, CardIcon, CardTone } from '@shared/cards';
import type { NotchAnswer, NotchButton, NotchVoice } from '@shared/ipc/areas/notch.contract';
import type { AssistantState } from '../store';

const LINE = 400;
const ROWS = 8;
const BUTTONS = 8;

const cut = (text: string, most = LINE): string =>
  text.length > most ? `${text.slice(0, most - 1)}…` : text;

/** Markdown as plain words: the glass draws no formatting. */
export function plainText(markdown: string): string {
  return markdown
    .replace(/```[^\n]*\n?/g, '')
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/^ {0,3}#{1,6}[ \t]+/gm, '')
    .replace(/^[ \t]*[-*+][ \t]+/gm, '• ')
    .replace(/^[ \t]*>[ \t]?/gm, '')
    .replace(/(\*\*|__)(.+?)\1/g, '$2')
    .replace(/(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])/g, '$1')
    .replace(/`([^`]*)`/g, '$1')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

interface Parts {
  icon?: CardIcon;
  tone?: CardTone;
  title: string;
  detail?: string;
  body?: string;
  rows?: Array<{ icon: CardIcon; title: string; detail?: string }>;
  buttons?: NotchButton[];
  footnote?: string;
}

const time = (ms: number): string =>
  new Date(ms).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });

function parts(card: Card): Parts {
  switch (card.kind) {
    case 'text':
      return {
        title: card.title ?? '',
        body: card.plain ? card.markdown : plainText(card.markdown),
        footnote: card.footnote,
      };
    case 'answer':
      return card.error
        ? { icon: 'error', tone: 'error', title: 'That did not work', detail: card.error }
        : {
            title: '',
            body: plainText(card.markdown),
            footnote: card.notice ?? card.model,
          };
    case 'status':
      return { icon: card.icon, tone: card.tone, title: card.title, detail: card.detail };
    case 'time': {
      const [title, detail] =
        card.focus === 'date'
          ? [card.dateText, card.timeText]
          : card.focus === 'day'
            ? [card.weekday, card.dateText]
            : [card.timeText, card.dateText];
      return { icon: 'clock', title, detail };
    }
    case 'weather': {
      const degree = card.units === 'imperial' ? '°F' : '°C';
      return {
        icon: 'weather',
        title: `${Math.round(card.current.temp)}${degree}  ${card.current.summary}`,
        detail: card.place,
        body: card.verdict,
        rows: card.days.slice(0, 5).map((day) => ({
          icon: 'weather',
          title: day.label,
          detail: `${Math.round(day.tempMax)}° / ${Math.round(day.tempMin)}°${
            day.precipChance > 0 ? ` · ${Math.round(day.precipChance)}% rain` : ''
          }`,
        })),
      };
    }
    case 'battery':
      return {
        icon: 'battery',
        title: card.hasBattery && card.percent !== undefined ? `${card.percent}%` : 'No battery',
        detail: card.charging ? 'Charging' : card.onAc ? 'Plugged in' : 'On battery',
      };
    case 'sysinfo':
      return {
        icon: 'cpu',
        title: 'This PC',
        detail: card.os,
        rows: [
          { icon: 'cpu', title: 'Processor', detail: `${Math.round(card.cpu.usagePercent)}%` },
          { icon: 'cpu', title: 'Memory', detail: `${Math.round(card.memory.usagePercent)}%` },
          {
            icon: 'cpu',
            title: `Disk ${card.disk.drive}`,
            detail: `${Math.round(card.disk.usagePercent)}%`,
          },
        ],
      };
    case 'calc':
      return { icon: 'calculator', title: card.resultText, detail: card.expression };
    case 'conversion':
      return { icon: 'convert', title: card.toText, detail: card.fromText };
    case 'definition':
      return {
        icon: 'book',
        title: card.word,
        detail: card.phonetic,
        body: card.meanings
          .slice(0, 3)
          .map((meaning) => `${meaning.partOfSpeech}: ${meaning.definitions[0]?.definition ?? ''}`)
          .join('\n'),
      };
    case 'timer': {
      const name = card.timerType[0]?.toUpperCase() + card.timerType.slice(1);
      return {
        icon: card.timerType === 'timer' ? 'timer' : 'alarm',
        title: card.label || name,
        detail:
          card.state === 'running'
            ? `${name} ends at ${time(card.endsAt)}`
            : card.state === 'done'
              ? 'Done'
              : 'Cancelled',
        buttons:
          card.state === 'running'
            ? [{ id: 'cancel-timer', label: 'Cancel', tone: 'neutral' }]
            : [],
      };
    }
    case 'notes':
      return {
        icon: 'note',
        title: card.title,
        detail: `${card.total} ${card.total === 1 ? 'note' : 'notes'}`,
        rows: card.notes.slice(0, ROWS).map((note) => ({ icon: 'note', title: note.text })),
      };
    case 'gallery':
      return {
        icon: 'help',
        title: 'Things you can say',
        rows: card.groups
          .flatMap((group) => group.commands)
          .slice(0, ROWS)
          .map((command) => ({
            icon: command.icon,
            title: command.examples[0] ?? command.title,
          })),
      };
    case 'confirm':
      return {
        icon: 'warning',
        tone: 'warning',
        title: card.title,
        detail: card.detail,
        buttons: [
          { id: 'confirm', label: card.confirmLabel, tone: card.danger ? 'danger' : 'primary' },
          { id: 'deny', label: 'Cancel', tone: 'neutral' },
        ],
      };
    case 'countdown':
      return {
        icon: 'power',
        tone: 'warning',
        title: card.title,
        detail: card.detail ?? `At ${time(card.endsAt)}`,
        buttons: [{ id: 'deny', label: 'Cancel', tone: 'danger' }],
      };
    case 'search':
      return {
        icon: card.engine === 'youtube' ? 'youtube' : 'search',
        title: card.query,
        detail: 'Search',
        buttons: [{ id: 'search', label: 'Open', tone: 'primary' }],
      };
    case 'screenshot':
      return { icon: 'screenshot', tone: 'success', title: 'Screenshot saved', detail: card.path };
    case 'task':
      return {
        icon: 'sparkle',
        title: card.task.instruction,
        body: plainText(card.task.answer ?? card.task.said?.at(-1) ?? ''),
      };
  }
}

const TONES: Record<CardTone, NotchAnswer['tone']> = {
  neutral: 'neutral',
  success: 'success',
  warning: 'warning',
  error: 'error',
};

/** The buttons every card may have: its own actions, "Open in browser" and "Copy". */
function common(card: Card): NotchButton[] {
  const actions: CardAction[] = card.actions ?? [];
  const buttons: NotchButton[] = actions.map((action, index) => ({
    id: `action:${index}`,
    label: cut(action.label),
    tone: 'neutral',
  }));
  if (card.openUrl) buttons.push({ id: 'open', label: 'Open in browser', tone: 'neutral' });
  if (card.copyText) buttons.push({ id: 'copy', label: 'Copy', tone: 'neutral' });
  return buttons;
}

export function notchAnswer(card: Card): NotchAnswer {
  const made = parts(card);
  return {
    id: cut(card.id, 100),
    icon: made.icon ?? 'sparkle',
    tone: TONES[made.tone ?? 'neutral'],
    title: cut(made.title),
    detail: cut(made.detail ?? ''),
    body: cut(made.body ?? '', 20_000),
    rows: (made.rows ?? []).slice(0, ROWS).map((row) => ({
      icon: row.icon,
      title: cut(row.title),
      detail: cut(row.detail ?? ''),
    })),
    buttons: [...(made.buttons ?? []), ...common(card)].slice(0, BUTTONS),
    footnote: cut(made.footnote ?? ''),
  };
}

const NOTHING: NotchVoice = {
  state: 'idle',
  words: '',
  input: '',
  hint: '',
  answer: null,
  notice: null,
};

export function notchView(state: AssistantState): NotchVoice {
  if (!state.visible) return NOTHING;
  const card = state.cards.at(-1);
  // A live conversation listens with its own microphone, and its words are the service's.
  const live = state.live;
  const thinking = state.pending || state.orb === 'thinking';
  const speaking = state.speaking || state.orb === 'speaking';
  // While a reply is spoken, the microphone that lets it be talked over is open too: listening only once it has words.
  const listening =
    (state.listening && !(speaking && !state.transcript.partial)) ||
    (live?.state === 'on' && state.orb === 'listening');
  const voiceState = listening
    ? 'listening'
    : thinking
      ? 'thinking'
      : speaking
        ? 'speaking'
        : card
          ? 'idle'
          : 'open';
  const words =
    live?.state === 'on' && speaking
      ? live.words
      : listening
        ? state.transcript.partial
        : state.transcript.partial || state.transcript.final;
  const notice = state.notice;
  return {
    state: voiceState,
    words: words.slice(-4_000),
    input: state.input.slice(-4_000),
    hint: 'Ask anything',
    // The answer to the words before stays until the next one comes.
    answer: card && !(thinking && words) ? notchAnswer(card) : null,
    notice: notice
      ? {
          text: cut(notice.text),
          tone:
            notice.tone === 'error' ? 'error' : notice.tone === 'warning' ? 'warning' : 'neutral',
          button:
            notice.actionLabel && notice.onAction
              ? { id: 'notice', label: cut(notice.actionLabel), tone: 'primary' }
              : null,
        }
      : null,
  };
}
