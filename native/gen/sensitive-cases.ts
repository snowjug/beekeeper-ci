// What Photo assist finds to blur in a screenshot's words (src/main/studio/sensitive.ts), for the Rust port: each case is
// lines of text laid out as words 10 px a character, with the boxes found in them. A value of the shape of a token is
// kept in pieces, so that no file here holds one.
import { detectSensitiveRegions, type SensitiveLine } from '../../src/main/studio/sensitive';

type Pieces = readonly string[];

interface Case {
  /** Each line's text, in pieces that are joined, and its top. */
  lines: ReadonlyArray<readonly [Pieces, number]>;
  padding?: number;
  size?: readonly [number, number];
}

const CHAR = 10;
const HEIGHT = 20;

/** Words laid out left to right: 10 px a character and a 10 px gap. */
function laidOut(pieces: Pieces, y: number): SensitiveLine {
  let x = 0;
  return {
    words: pieces
      .join('')
      .split(' ')
      .filter(Boolean)
      .map((text) => {
        const bbox = { x, y, width: text.length * CHAR, height: HEIGHT };
        x += (text.length + 1) * CHAR;
        return { text, bbox };
      }),
  };
}

/** One line at y = 100, without padding. */
const one = (...pieces: string[]): Case => ({ lines: [[pieces, 100]], padding: 0 });

const TEXTS = [
  'Contact john.doe@example.com today',
  'a_b+tag@sub.domain.co.in',
  'EMAIL: USER@EXAMPLE.ORG',
  'Send to me@x.io.',
  'user@localhost',
  'at sign @ alone',
  'twitter @handle here',
  'not an email: a@b',
  'mail:john@x.com',
  'Card 4111 1111 1111 1111 expires 12/27',
  'Card 4111-1111-1111-1111 expires 12/27',
  'Card 4111111111111111 expires 12/27',
  'Card 5500 0000 0000 0004 expires 12/27',
  'Card 3782 822463 10005 expires 12/27',
  'Card 6011 0009 9013 9424 expires 12/27',
  '4111 1111 1111 1112',
  '1234 5678 9012 3456',
  '0000 0000 0000 0000',
  '1111 1111 1111 1111',
  '4111 1111',
  'Total 4111',
  'Ref 12345 4111 1111 1111 1111',
  'Pay 4111 1111 1111 1111 now',
  'Call +91 98765 43210 now',
  'Call +91-98765-43210 now',
  'Call 98765 43210 now',
  'Call 9876543210 now',
  'Call +1 (415) 555-2671 now',
  'Call (415) 555-2671 now',
  'Call 415-555-2671 now',
  'Call 415.555.2671 now',
  'Call +44 20 7946 0958 now',
  'Call +49 30 901820 now',
  '2026-11-11',
  '13:45:12',
  '192.168.100.200',
  '10.0.19045.5555',
  '$12,345,678.90',
  'Order 1234567',
  'Year 2026',
  'Room 12345',
  'v1.2.3.4',
  'ID 2345 6789 0123 issued',
  'ID 2345-6789-0123 issued',
  'ID 234567890123 issued',
  'ID 9123 4567 8901 issued',
  'ID 1234 5678 9012',
  'ID 0234 5678 9012',
  'ID 2345 6789',
  'ID 2345 6789 0123 4',
  'Mobile 919876543210',
  'password: hunter2',
  'Password : hunter2',
  'Password = hunter2',
  'password:hunter2',
  'pwd=abc123',
  'pwd: abc123',
  'Your password is hunter2',
  'passcode: 8841',
  'OTP 482913',
  'Your OTP is 482913',
  'otp: 4829',
  'CVV: 123',
  'cvv 123',
  'PIN 1234',
  'Bearer abcdef1234567890abcd',
  'api_key=sk12345',
  'Forgot password? Click here',
  'password reset link',
  'Enter your password below',
  'OTP expires in 5 minutes',
  'Enter the OTP sent to you',
  'the secret garden',
  'pin the tab',
  'run pwd to see the folder',
  'Bearer short',
  'password:',
  'key internationalization end',
  'SOME_LONG_CONSTANT_NAME_V2_FINAL',
  'https://example.com/path/to/some/very/long/resource123456',
  'C:\\Users\\someone\\Documents\\report-2024-final.docx',
  'abcdefghijklmnopqrstuvwxyz',
  '12345678901234567890123456',
  'short1234token',
  'The quick brown fox jumps over 13 lazy dogs',
  '4111 1111 1111 1111',
  'someone.with.a.long.name@example-domain-name.com',
  // Around the edges of the rules.
  'Téléphone: +33 1 23 45 67 89',
  'Mot de passe password: héslo',
  'token: "abc" , PIN is 12',
  '¹²³ 4111 1111 1111 1111 ¹²³',
  // What overlaps is covered whole.
  'password: alice@example.com!PrivateSuffix9 now',
  'token=9876543210abcdefghij1234567890',
  '+91 98765 43210 9876543210',
];

const TOKENS: Pieces[] = [
  ['gh', 'p_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef1234'],
  ['sk-', 'proj-AbCdEf1234567890AbCdEf12'],
  ['AKIA', 'IOSFODNN7EXAMPLE'],
  ['xox', 'b-1234567890-abcdefghij'],
  ['AIza', 'SyA-1234567890abcdefghijklmnopqrstu'],
  [
    'eyJ',
    'hbGciOiJIUzI1NiJ9.',
    'eyJzdWIiOiIxMjM0NTY3ODkwIn0',
    '.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U',
  ],
  ['d41d8cd98f00b204', 'e9800998ecf8427e'],
  ['Zm9vYmFyMTIzNDU2', 'Nzg5MGFiY2RlZmdo'],
];

const CASES: readonly Case[] = [
  ...TEXTS.map((text) => one(text)),
  ...TOKENS.map((token) => one('key ', ...token, ' end')),
  one('token="', 'd41d8cd98f00b204', 'e9800998ecf8427e",'),
  { lines: [] },
  { lines: [[['   '], 100]] },
  {
    lines: [
      [['Phone 415-555-2671'], 300],
      [['Mail anna@example.com'], 100],
      [['password: hunter2'], 200],
    ],
    padding: 0,
  },
  { lines: [[['anna@example.com'], 4]], padding: 6, size: [150, 40] },
  { lines: [[['anna@example.com'], 50]] },
  { lines: [[['mail:a@b.io'], 100]], padding: 0 },
];

export function sensitiveCases() {
  return CASES.map(({ lines, padding, size }) => ({
    lines,
    padding: padding ?? 4,
    size: size ?? null,
    regions: detectSensitiveRegions(
      lines.map(([pieces, y]) => laidOut(pieces, y)),
      {
        ...(padding === undefined ? {} : { padding }),
        ...(size === undefined ? {} : { bounds: { width: size[0], height: size[1] } }),
      },
    ),
  }));
}
