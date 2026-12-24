// The requests, files and follow-ups that the Rust app must read as the TypeScript does (file_query.rs).
import { allCommands, createCommandEngine } from '../../src/main/commands';
import type { ConversationTurn } from '../../src/shared/cards';
import {
  describeFileQuery,
  isEmptyFileQuery,
  matchesFileQuery,
  parseFileQuery,
  rankName,
  type FileEntry,
} from '../../src/shared/hive/tools/fileQuery';

/** A Wednesday. */
export const FILE_NOW = Date.UTC(2026, 10, 18, 14, 30);

export const FILE_REQUESTS: readonly string[] = [
  'my resume',
  'resume.pdf',
  'the tax pdfs from last month',
  'PDFs about taxes from last month in downloads',
  'large videos in my downloads',
  'huge files',
  'big photos from this year',
  'files named budget',
  'folders called projects',
  'folders',
  'files and folders called draft',
  'documents bigger than 5mb',
  'files over 1.5 gb in documents folder',
  'files between 10 and 20 mb',
  'files between 100 kb and 2 mb',
  'videos smaller than 300 megabytes',
  'files at least 2gb',
  'spreadsheets modified in march',
  'presentations since 2023',
  'photos from june 2025',
  'photos before june',
  'files after january',
  'files until march 2026',
  'files in december',
  'files from 1850',
  'documents from the last 3 days',
  'files older than 2 weeks',
  'files older than 6 months',
  'files changed today',
  'files from yesterday',
  'files since yesterday',
  'documents from this week',
  'documents from last week',
  'files from this month',
  'files since last month',
  'files from last year',
  'recent downloads',
  'recently changed documents in the desktop folder',
  'recent files older than 30 days',
  'screenshots from last week',
  'the screenshot of the login page',
  '*.xlsx files',
  '.md files about plans',
  'docx files',
  'pdf',
  'mp3s',
  'zips and installers',
  'a file named "Quarterly Report 2025" from last year',
  "files called 'march plan'",
  'the file named month.pdf',
  'a file named large report.pdf',
  'files named 1.5mb',
  'file called the big one',
  'named',
  'called.pdf',
  'my files',
  'something',
  'what did i save yesterday',
  'Café menu',
  'CAFÉ photos',
  'resume in pictures',
  'music on my desktop',
  'budget from november 2025 in documents',
  'files from the past 24 hours',
  'logo pictures in downloads folder',
  'the invoice from Q3',
  'notes.txt',
  '   ',
  'фото из отпуска',
  'मेरी कहानी',
  'ｒｅｓｕｍｅ',
];

const day = (year: number, month: number, date: number): number => Date.UTC(year, month, date, 12);

export const FILE_ENTRIES: readonly FileEntry[] = [
  { name: 'Resume.pdf', kind: 'file', sizeBytes: 120_000, modifiedAt: day(2026, 10, 1) },
  { name: 'my-resume final.docx', kind: 'file', sizeBytes: 45_000, modifiedAt: day(2026, 9, 3) },
  { name: 'Tax 2025.pdf', kind: 'file', sizeBytes: 2_000_000, modifiedAt: day(2026, 9, 20) },
  { name: 'taxes-notes.txt', kind: 'file', sizeBytes: 900, modifiedAt: day(2026, 10, 18) },
  {
    name: 'holiday video.mp4',
    kind: 'file',
    sizeBytes: 2_500_000_000,
    modifiedAt: day(2026, 5, 9),
  },
  { name: 'clip.mov', kind: 'file', sizeBytes: 150_000_000, modifiedAt: day(2026, 10, 17) },
  { name: 'Budget 2025.xlsx', kind: 'file', sizeBytes: 3_000_000, modifiedAt: day(2025, 10, 4) },
  { name: 'budget', kind: 'folder', sizeBytes: 0, modifiedAt: day(2026, 2, 2) },
  { name: 'Projects', kind: 'folder', sizeBytes: 0, modifiedAt: day(2026, 10, 16) },
  {
    name: 'screenshot 2026-11-12.png',
    kind: 'file',
    sizeBytes: 400_000,
    modifiedAt: day(2026, 10, 12),
  },
  { name: 'login screenshot.png', kind: 'file', sizeBytes: 400_000, modifiedAt: day(2026, 10, 10) },
  { name: 'Café Menu.pdf', kind: 'file', sizeBytes: 70_000, modifiedAt: day(2026, 7, 1) },
  {
    name: 'Cafe\u0301 photo.jpg',
    kind: 'file',
    sizeBytes: 7_000_000,
    modifiedAt: day(2026, 3, 30),
  },
  { name: 'month.pdf', kind: 'file', sizeBytes: 10_000, modifiedAt: day(2025, 2, 1) },
  { name: 'large report.pdf', kind: 'file', sizeBytes: 150_000_000, modifiedAt: day(2026, 0, 15) },
  {
    name: 'Quarterly Report 2025.pptx',
    kind: 'file',
    sizeBytes: 9_000_000,
    modifiedAt: day(2025, 11, 2),
  },
  { name: 'march plan.md', kind: 'file', sizeBytes: 5_000, modifiedAt: day(2026, 2, 5) },
  { name: 'фото из отпуска.jpg', kind: 'file', sizeBytes: 5_000_000, modifiedAt: day(2026, 6, 1) },
  { name: 'मेरी कहानी.txt', kind: 'file', sizeBytes: 3_000, modifiedAt: day(2026, 10, 2) },
  { name: 'setup.exe', kind: 'file', sizeBytes: 90_000_000, modifiedAt: day(2026, 10, 3) },
  { name: 'backup.zip', kind: 'file', sizeBytes: 600_000_000, modifiedAt: day(2024, 4, 4) },
  { name: '.gitignore', kind: 'file', sizeBytes: 20, modifiedAt: day(2026, 10, 3) },
];

/** What is said after a search showed two files and a folder. */
export const FILE_FOLLOW_UPS: readonly string[] = [
  'open 2',
  'open 2nd',
  'open the first one',
  'open the second file',
  'launch number 3',
  'open result #2',
  'open 9',
  'open 0',
  'show 1 in explorer',
  'show the third one in file explorer',
  'reveal 2 in explorer',
  'find 1 in explorer',
  'open it',
  'show it in explorer',
  'open that file',
  'open two',
  'open 11th',
];

export function fileCases(): unknown {
  const now = new Date(FILE_NOW);
  const engine = createCommandEngine({ modules: allCommands });
  const found = [
    { path: 'C:\\Users\\Asha\\Documents\\Resume.pdf', kind: 'file' },
    { path: 'C:\\Users\\Asha\\Downloads\\Tax 2025.pdf', kind: 'file' },
    { path: 'C:\\Users\\Asha\\Documents\\budget', kind: 'folder' },
  ];
  const turn = (commandId: string, count: number, age: number): ConversationTurn => ({
    id: 't1',
    at: FILE_NOW - age,
    text: 'find my resume',
    commandId,
    slots: {},
    context: { found: found.slice(0, count) },
  });
  const read = (text: string, turns: ConversationTurn[]): unknown => {
    const intent = engine.parse(text, { now, turns, heard: false });
    return intent === null ? null : [intent.command.id, intent.slots];
  };
  return {
    now: FILE_NOW,
    entries: FILE_ENTRIES,
    cases: FILE_REQUESTS.map((request) => {
      const query = parseFileQuery(request, now);
      return {
        request,
        query,
        empty: isEmptyFileQuery(query),
        described: describeFileQuery(query),
        matched: FILE_ENTRIES.flatMap((entry, at) =>
          matchesFileQuery(query, entry) ? [[at, rankName(query, entry.name)]] : [],
        ),
      };
    }),
    followUps: [
      ['search-files', 3, 60_000],
      ['search-files', 1, 60_000],
      ['found-file', 3, 60_000],
      ['search-files', 3, 11 * 60_000],
      ['web-search', 3, 60_000],
    ].flatMap(([commandId, count, age]) =>
      FILE_FOLLOW_UPS.map((text) => ({
        text,
        turn: [commandId, count, age],
        read: read(text, [turn(commandId as string, count as number, age as number)]),
      })),
    ),
    found,
  };
}
