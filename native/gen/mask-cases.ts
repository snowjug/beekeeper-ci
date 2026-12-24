// What the masker of sensitive values hides (src/main/guardian/mask.ts), for the Rust port: the inputs of its tests and
// generated ones, with what the app makes of them. A value of the shape of a token is kept in pieces, so that no file
// here holds one.
import {
  describeHidden,
  hideJoined,
  hideLines,
  hidePicture,
  hideSensitive,
  linesOfSplitValues,
  linesOfWrappedValues,
} from '../../src/main/guardian/mask';

/** A seeded generator, so that the file is the same each time it is written. */
function generator(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const random = generator(20261224);
const below = (n: number): number => Math.floor(random() * n);
const pick = <T>(list: readonly T[]): T => list[below(list.length)] as T;
const many = <T>(count: number, make: (at: number) => T): T[] =>
  Array.from({ length: count }, (_, at) => make(at));

const join = (...pieces: string[]): string => pieces.join('');
const DASHES = '-'.repeat(5);
const begin = (kind: string): string => `${DASHES}BEGIN ${kind}${DASHES}`;
const end = (kind: string): string => `${DASHES}END ${kind}${DASHES}`;

const AWS = join('AK', 'IAIOSFODNN7EXAMPLE');
const GITHUB = join('gh', 'p_', 'a1B2c3D4e5'.repeat(4));
const GITHUB_PAT = join('github', '_pat_', '11ABCDEFG0123456789_abcdefghij');
const SLACK = join('xo', 'xb-123456789012-abcdefghijkl');
const STRIPE = join('sk', '_live_', 'Ab3dEf6hIj'.repeat(3));
const OPENAI = join('s', 'k-', 'Zy9xWv8uTs'.repeat(5));
const GOOGLE = join('AI', 'za', 'SyA-9_abcdEFGH1234'.repeat(2).slice(0, 35));
const JWT = join(
  'ey',
  'JhbGciOiJIUzI1NiJ9',
  '.ey',
  'JzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1r',
);
const SHORT_JWT = join('ey', 'J', 'abcdefghij', '.ey', 'J', 'klmnopqrst', '.signature1');
const TOKENS = [AWS, GITHUB, GITHUB_PAT, SLACK, STRIPE, OPENAI, GOOGLE, JWT, SHORT_JWT];
const KEY = [
  begin('RSA PRIVATE KEY'),
  'MIIEowIBAAKCAQEA7',
  'q1w2e3r4t5y6u7i8o9p0',
  end('RSA PRIVATE KEY'),
].join('\n');

const AUTH_TOKEN = ((): string => {
  // A header that spells the start of another token.
  const header = Buffer.from(JSON.stringify({ alg: 'HS256', x: 'xx\u03de\u0210' })).toString(
    'base64url',
  );
  const payload = Buffer.from(JSON.stringify({ sub: 'someone' })).toString('base64url');
  return `${header}.${payload}.not_a_real_signature`;
})();

/** The inputs of tests/unit/main/guardian/mask.test.ts and of the other tests of what is hidden. */
function testInputs(): string[] {
  // Longer than what is looked at for the last line of a key, and short.
  const body = `${'MIIEvQIBADANBgkqhkiG9w0BAQEFAASC'.repeat(2)}\n`.repeat(130);
  const short = body.slice(0, 65 * 5);
  const key = `ghp_${'a1B2'.repeat(10)}`;
  const longLived = ['QUJD'.repeat(16), 'QUJD'.repeat(16)];
  return [
    'Visa 4111 1111 1111 1111 expires 12/29',
    'Card: 4111-1111-1111-1111.',
    'Amex 3782 822463 10005 on file',
    'pay with 5555555555554444 today',
    'Discover 6011 1111 1111 1117',
    'JCB 3530 1113 3330 0000',
    'Visa 4111 1111 1111 1111 3.5 stars',
    'numbers 123-45-6789 12 123-45-6789',
    'order 4111 1111 1111 1112',
    'ref 1234 5678 9012 3452',
    'at 1700000000000 ms',
    'call +1 415 555 2671 or 415-555-2671',
    'on 2024-12-21, version 3.11.2',
    'ref 4111 1111 11',
    `Authorization ${AUTH_TOKEN}`,
    AUTH_TOKEN,
    '-eyJ'.repeat(30),
    `id-${SHORT_JWT}`,
    `before\n${KEY}\nafter`,
    [begin('PRIVATE KEY'), 'MIIEvQIBADANBgkqhkiG9w0BAQEFAASC'].join('\n'),
    `id ${AWS} here`,
    `token ${GITHUB} ok`,
    SLACK,
    STRIPE,
    OPENAI,
    GOOGLE,
    `jwt ${JWT}`,
    'Authorization: Bearer abcdefghijklmnopqrstuvwxyz0123456789',
    'postgres://admin:s3cr3t-pw@db.example.com:5432/app',
    'password: hunter2',
    '{"password": "abc123xyz"}',
    'PIN = 4821',
    'CVV: 123',
    'api_key=abcd1234efgh5678',
    'client secret: Xy12ab34',
    'the password is hunter2.',
    `${begin('PRIVATE KEY')}\n${body}${end('PRIVATE KEY')}\nafter`,
    `${begin('PRIVATE KEY')}\n${short}`,
    `${short.slice(10)}${end('PRIVATE KEY')}\nafter`,
    `${begin('RSA PRIVATE KEY')}\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-256-CBC,0123\n\n${body}${end('RSA PRIVATE KEY')}\nafter`,
    `${KEY}\n${KEY}`,
    [begin('PRIVATE KEY'), begin('PRIVATE KEY'), 'AAA', end('PRIVATE KEY'), 'after'].join('\n'),
    'Your password is incorrect',
    'Password: Required',
    'password is too weak',
    'Forgot your password?',
    'Enter a password of at least 8 characters.',
    'The token expires in 5 minutes.',
    'api key: none',
    'pin: ----',
    'Secret agent Smith',
    'SSN 123-45-6789 on file',
    'Aadhaar 2345 6789 0123',
    'pay GB82 WEST 1234 5698 7654 32 today',
    'DE89370400440532013000',
    'GB82 WEST 1234 5698 7654 33',
    '000-12-3456 and 666-12-3456 and 900-12-3456',
    'ref AB12 CD34 EF56',
    '+91 98765 43210',
    'DB_PASSWORD=demo-only',
    'dbPassword: x123yz',
    'X-API-Key: abcdef123456',
    'user=bee\nMY_SECRET_TOKEN=abc123xyz\nport=1',
    '{"password": "blue bicycle 7"}',
    "password = 'two words 12'",
    'The password is "coffee7".',
    'the pin is \u201c4821\u201d',
    '<p>Password: demo-only</p><p>Ready</p>',
    '<td>PIN: 4821</td><td>ok</td>',
    'spin: 3 turns',
    'ping: 12ms',
    'shipping: tracking123',
    'secretary: Jane Smith',
    'The tokenizer: fast',
    'mypassword is mine',
    'Password: ****',
    'password: "required"',
    'Authorization: Bearer mF_9.B5f-4.1JqM',
    'Authorization: Basic dGVzdDp0ZXN0',
    'authorization=abcdef',
    'Host: a.org\nAuthorization: Bearer abc\nAccept: */*',
    'Proxy-Authorization: Basic Zm9vOmJhcg==',
    'YEAR CARD\n2026 4111 1111 1111 1111',
    '12 2026 4111-1111-1111-1111',
    'Card 4111\u00a01111\u00a01111\u00a01111',
    'Card 4111\u202f1111\u202f1111\u202f1111.',
    'Amex 3782\u00a0822463\u00a010005',
    'Pay ES91 2100 0418 4502 0005 1332 EUR',
    'ES91 2100 0418 4502 0005 1332 EURO today',
    'FR76 3000 6000 0112 3456 7890 189 is mine',
    'NL91 ABNA 0417 1643 00.',
    'DE89\u00a03704\u00a00044\u00a00532\u00a00130\u00a000',
    'ref AB12 CD34 EF56 GH78',
    'In 2026 4111 pages at 1111 each',
    'ES91 2100 0418 4502 0005 1333 EUR',
    [
      begin('PRIVATE KEY'),
      'YWJj',
      '',
      '### Server certificate',
      begin('CERTIFICATE'),
      'ZGVm',
      end('CERTIFICATE'),
      'Status: ready',
    ].join('\n'),
    [
      begin('RSA PRIVATE KEY'),
      'AAAA',
      end('CERTIFICATE'),
      'after',
      end('RSA PRIVATE KEY'),
      'tail',
    ].join('\n'),
    'password: "FirstWord7 SecretRemainder8"',
    'password: "FirstWord7,SecretRemainder8"',
    'password: "FirstWord7\'SecretRemainder8"',
    "password: 'FirstWord7\"SecretRemainder8'",
    'password: "FirstWord7 SecretRemainder8',
    `password: "${'A'.repeat(300)} SecretRemainder8"`,
    'seed phrase: FirstWord7 SecretRemainder8',
    'Recovery phrase = FirstWord7 second SecretRemainder8',
    'mnemonic: FirstWord7 SecretRemainder8',
    'seed phrase: "FirstWord7 SecretRemainder8"',
    `api_key: ${'A'.repeat(100)}SecretRemainder8`,
    `api_key=${'A'.repeat(600)}SecretRemainder8`,
    `the password is ${'a1'.repeat(60)}SecretRemainder8`,
    `Authorization: Bearer ${'A'.repeat(700)}SecretRemainder8`,
    '{"password":"FirstWord7\\"SecretRemainder8"}',
    'password: "FirstWord7\\\\\\"SecretRemainder8"',
    "password: 'FirstWord7\\'SecretRemainder8'",
    '{"seed phrase": "FirstWord7 \\" SecretRemainder8"}',
    'the password is "FirstWord7\\"SecretRemainder8"',
    'password:\u00a0FirstWord7SecretRemainder8',
    'api_key\u00a0=\u202fFirstWord7SecretRemainder8',
    '"password"\u3000:\u2009"FirstWord7 SecretRemainder8"',
    'Authorization:\u00a0Bearer\u00a0FirstWord7SecretRemainder8',
    'the password\u00a0is\u00a0FirstWord7SecretRemainder8',
    'seed phrase:\u00a0FirstWord7 SecretRemainder8',
    'seed phrase: abandon ability able\nNext line stays',
    '<p>Seed phrase: abandon ability able</p><p>ok</p>',
    'Write down your seed phrase.',
    'seed phrase: none',
    'Recovery phrase: Required',
    'A mnemonic device helps you remember.',
    'ES9121000418450200051332',
    'ES9121000418450200051332 PAID',
    'ES91 2100 0418 4502 0005 1332 PAID',
    'ES91 2100 0418 4502 0005 1332 EUR 120.00',
    'Authorization:\u00a0Bearer\u00a0Short7Key',
    'Authorization\u2009=\u3000Basic\u00a0Short7Key',
    'seed phrase:\u00a0abandon ability able',
    'password\u2003:\u202fHunter2x',
    'password:\nHunter2x',
    `password: "${key} PrivatePasswordSuffix987"`,
    `password: ${key}.PrivatePasswordSuffix987`,
    `the password is ${key}.PrivatePasswordSuffix987`,
    'password: "[demo]PrivatePassword987"',
    'password: [demo]PrivatePassword987',
    'api_key = [x]PrivateSuffix9876',
    'the password is [demo]PrivatePassword987',
    'the password is 5 characters long',
    'the PIN is 42 here',
    ...['redacted', 'removed', 'filtered', '[REDACTED]', '[removed]', '[Required]'].flatMap(
      (word) => [`password: ${word}`, `api_key = ${word}`],
    ),
    'password: "[password hidden]"',
    'password: [password hidden]',
    "password = '[password hidden]'",
    'api_key = [key hidden]',
    'seed phrase: [key hidden]',
    'the password is [password hidden]',
    'pin: [card number hidden]',
    ...['Bearer demo123', 'Basic Zm9vOmJhcg==', 'Short7Key', 'token abc'].map((credential) =>
      JSON.stringify({ Authorization: credential }),
    ),
    "Proxy-Authorization: 'Basic Zm9vOmJhcg=='",
    'authorization="Bearer demo123"',
    '{"Authorization":"Bearer [key hidden]"}',
    '{"Authorization":"[key hidden]"}',
    'Authorization: Bearer [key hidden]',
    ...['\n', '\r\n'].map((ending) =>
      ['before', begin('RSA PRIVATE KEY'), ...longLived, end('RSA PRIVATE KEY'), 'after'].join(
        ending,
      ),
    ),
    'card 4111 1111 1111 1111, other 5555 5555 5555 4444, password: hunter2, ssn 123-45-6789',
    `${KEY} and password: hunter2 and 4111 1111 1111 1111`,
    '',
    '1 '.repeat(60),
    '1-'.repeat(60),
    'password: '.repeat(20),
    begin('PRIVATE KEY').repeat(5),
    'A'.repeat(200),
    `seed phrase: ${'word '.repeat(30)}`,
    'seed phrase: '.repeat(12),
    'password:"'.repeat(15),
    `password: ${'['.repeat(100)}`,
    `${end('PRIVATE KEY')}\n`.repeat(5),
    `${`${'A'.repeat(64)}\n`.repeat(5)}${`${end('PRIVATE KEY')}\n`.repeat(5)}`,
    `${begin('PRIVATE KEY')}\n${'Abc-def\n'.repeat(20)}`,
    `${' '.repeat(50)}!\n${end('PRIVATE KEY')}`,
    'password: ['.repeat(15),
    `password: [${'a'.repeat(40)}]${'b'.repeat(40)}`,
    `password: ${'[key hidden]'.repeat(10)}`,
    'the password is [key hidden]'.repeat(6),
    'Authorization: "[key hidden]'.repeat(7),
    `{"Authorization":"${'A'.repeat(200)}`,
    '{"password":\n"DemoPasswordOnly987"}',
    '{"apiKey" :\r\n   "abc123def456ghi"}',
    '{\n  "db_password"\n  : "correct horse battery"\n}',
    '{"recovery phrase":\n"apple banana cherry"}',
    '{"password":\n"required"}',
    '{"password":\n{"minLength": 8}}',
    'Forgot your password:\nClick the link we send you.',
    'password: hunter2swordfish',
    'At that place: password: hunter2swordfish',
    'Click "4111 1111 1111 1111"',
    'Click "4111\u200b1111\u200b1111\u200b1111"',
    'In the window "passw\u200bord: hunter2swordfish".',
    'Click "4111  1111  1111  1111"',
    'Click "4111\t1111\t1111\t1111"',
    '+ password: hunter2swordfish',
    '4111\n1111\n1111\n1111',
    'total 4111  1111  1111  1111',
    'before\n4242\n4242 4242 4242\nafter',
    `${'x'.repeat(60)} 4111 1111 1111 1111 and more words`,
    `${'&#32;'.repeat(5)}4111111111111111`,
    `password: "${'p'.repeat(90)}" ${'x'.repeat(30)} 4111111111111111 and more`,
    'Card  number 4111',
    'Pay\u200b 4111 1111 1111 1111',
    'P\u0130N: 4821',
    'Pass\u200bword: 4821x',
    'card 4111 1111 1111 1111 paid',
    'token: 4111',
  ];
}

/** Where the order of the passes, or how a pattern is read, decides what is hidden. */
function edgeInputs(): string[] {
  const part = (letter: string): string => join('ey', 'J', letter.repeat(8));
  return [
    // A token whose parts read as the start of another one.
    ['a', 'b', 'c', 'd', 'e'].map(part).join('.'),
    `x${part('a')}.${part('b')}.${part('c')}.dddddddd`,
    // The Social Security numbers are hidden first, and then what stands beside one reads as an Aadhaar number.
    '123-45-6789 2345 6789 0123',
    '2345 6789 0123 123-45-6789',
    // Names at a hump of camel case, and inside words.
    'a1Password: Abc123xyz',
    'aPassword: Abc123xyz',
    'APassword: Abc123xyz',
    'A1password: Abc123xyz',
    'Authorization: Bearer\nnext',
    'seed phrase:   ',
    'seed phrase:    \nnext',
    'seed phrase: a<b',
    'seed phrase:\u00a0\u00a0ab<',
    'the password is \u201c\u201d and 12',
  ];
}

const NAMES = [
  ...['password', 'Password', 'PASSWORD', 'passwd', 'pwd', 'passphrase', 'passcode', 'pin', 'PIN'],
  ...['pin code', 'otp', 'one-time code', 'one time password', 'one-time password', 'cvv', 'cvv2'],
  ...['CVC', 'cvc2', 'security code', 'api key', 'api_key', 'apikey', 'API-Key', 'secret', 'token'],
  ...['secret key', 'access token', 'auth key', 'private key', 'client secret', 'license key'],
  ...['licence_key', 'product-key', 'recovery key', 'recovery code', 'recovery phrase'],
  ...['seed phrase', 'secret phrase', 'backup phrase', 'Wallet Phrase', 'mnemonic'],
  ...['mnemonic phrase', 'authorization', 'Proxy-Authorization', 'DB_PASSWORD', 'dbPassword'],
  ...['myToken', 'MY_SECRET_TOKEN', 'userPin', 'PINcode', 'X-API-Key', 'spin', 'shipping'],
  ...['secretary', 'tokenizer', 'mypassword', 'compass', '1password', 'a1Password', 'xPin'],
  // Letters that JavaScript's /i does not fold to ASCII ones, and other look-alikes.
  ...['pa\u017f\u017fword', 'to\u212aen', 'P\u0130N', 'p\u0131n', 'pássword', 'pa\u200bssword'],
  ...['ｐａｓｓｗｏｒｄ', 'आpassword', 'épin', '😀pin', 'Öpassword', 'ßecret'],
];

const SEPARATORS = [
  ...[':', '=', ': ', ' = ', ' : ', '":"', '": "', "': '", '="', "='", ' is ', ' Is ', ' IS '],
  ...["'s ", "'S ", ' is\u00a0', '\u00a0is ', ' ', '\t:\t', '\u00a0:\u00a0', '\u3000=\u2009'],
  ...['\u202f:\u202f', ':\n', '\n:\n', '": \n"', '"\r\n: "', ':  ', '-', ' - ', '::', '=>', ' := '],
  ...['\u0085:', '\ufeff:', ':\u2028', ':\ufeff', ' was ', ' is  ', '  is  ', ' is:', '\n'],
  ...[':\u1680\u2000\u200a\u205f', ': \u0085', ' is \u3000', '  :   ', ' =   ', '" : "', "'='"],
];

const VALUES = [
  ...['hunter2', 'Hunter2x', '4821', '42', '5', 'abc123xyz', 'required', 'none', 'Unknown', 'NULL'],
  ...['unKnown', '[REDACTED]', '[Required]', '[password hidden]', '[key hidden]', '[KEY HIDDEN]'],
  ...['[key hidden]x9', 'x[key hidden]', '[demo]Private987', 'a b c', '"quoted value 7"'],
  ...["'single 8'", '\u201ccurly 9\u201d', '\u201cunclosed 9', '""', '""abc123', '""', '"'],
  ...['"unterminated 9', "'x\\'y'", '"x\\"y1"', 'x', 'xy', 'ab', '😀x', '😀', '💥1', '💥💥', 'é12'],
  ...['\\"esc\\"1', 'a\\', '"a\\\n"', 'abc,def', 'ab;cd', 'foo)bar', 'abc<def', '<b>', '[x]'],
  ...['[]', '[]abc', '[a"b]c1', '[[[', 'Tr0ub4dor&3', 'p@ss.w0rd!', '....', '----', '***', '1234.'],
  ...['1234)?!', 'one two three', 'correct horse battery staple', 'Bearer', 'basic', '  ab  '],
  ...['Basic dGVzdA==', 'Bearer abc.def', 'token abc123', '4111 1111 1111 1111', '123-45-6789'],
  ...TOKENS,
];

const PREFIXES = [
  ...['', 'my ', 'x', 'X', 'the ', '{"', '<p>', '\n', '1', 'a', '_', '-', 'é', '😀', ' ', '\u00a0'],
  ...['.', '"', "'", 'Your ', '{ "user": "a", "', '- ', '# ', 'export ', '?', '&'],
];
const SUFFIXES = [
  ...['', '.', '!', '?', ')', '.)', ' ok', '</p>', '"}', ',', ';', '\nnext line', ' 123', 'x'],
  ...[' 4111', '\r\nsecond', '&x=1', '" }', "'", ' and more', '\u201d', '\n\nlast'],
];

function namedInputs(): string[] {
  const forms = ['password: ', '"password": ', 'seed phrase: ', 'the password is '];
  return [
    ...NAMES.map((name, at) => `${name}${at % 2 ? ': ' : ' is '}${pick(VALUES)}`),
    ...SEPARATORS.flatMap((sign) => [
      `password${sign}Abc123xyz`,
      `${pick(['api_key', 'secret', 'pin', 'seed phrase'])}${sign}${pick(VALUES)}`,
    ]),
    // Each value after two of the forms.
    ...VALUES.flatMap((value, at) => [
      `${forms[at % 4]}${value}`,
      `${forms[(at + 1 + (at % 3)) % 4]}${value}`,
    ]),
    ...many(
      150,
      () => `${pick(PREFIXES)}${pick(NAMES)}${pick(SEPARATORS)}${pick(VALUES)}${pick(SUFFIXES)}`,
    ),
  ];
}

function headerInputs(): string[] {
  const names = ['Authorization', 'authorization', 'AUTHORIZATION', 'Proxy-Authorization'];
  const odd = ['xauthorization', 'X-Authorization', 'authorizations', 'proxy_authorization'];
  const signs = [': ', ':', '=', '": "', "': '", ' : ', '\u00a0:\u00a0', '\n: ', ' '];
  const schemes = [
    ...['', 'Bearer ', 'bearer\u00a0', 'BASIC ', 'Token ', 'Digest ', 'Negotiate ', 'Bearer\n'],
    ...['Bearerx ', 'Bearer   ', 'Basic\t'],
  ];
  const credentials = [
    ...['abc', 'Short7Key', 'mF_9.B5f-4.1JqM', 'dGVzdDp0ZXN0', 'Bearer', 'basic', 'token', '😀'],
    ...['[key hidden]', '[Key Hidden]', '[password hidden]abc', 'abcdefghijklmnopqrstuvwxyz012'],
    ...['[x]', '<x>', '', JWT, GITHUB],
  ];
  const tails = ['', '"', "'", '"}', ' ok', ';', ',', '<br>', '\nAccept: */*'];
  const headers = many(
    90,
    () =>
      `${pick(random() < 0.8 ? names : odd)}${pick(signs)}${pick(['', '"', "'"])}` +
      `${pick(schemes)}${pick(credentials)}${pick(tails)}`,
  );
  const bearers = many(45, () => {
    const word = pick(['Bearer', 'bearer', 'BASIC', 'Basic', 'xBearer', '_Basic', 'é Basic']);
    const space = pick([' ', '  ', '\t', '\n', '\u00a0', '\ufeff', '\u0085', '', '\u2028']);
    const token = 'abcDEF012._~+/=-'.repeat(2).slice(below(4), 17 + below(12));
    return `${pick(['', 'say ', '"'])}${word}${space}${token}${pick(['', '=', ' x', '"', '/+'])}`;
  });
  const addresses = many(60, () => {
    const scheme = pick([
      ...['postgres://', 'https://', 'a://', 'ab://', 'AB://', 'git+ssh://', 'x.y-z://', '1ab://'],
      ...['xpostgres://', 'averyveryveryverylongscheme://', 'é://', 'http:/', '.ftp://', '-ab://'],
    ]);
    const user = pick(['admin', 'a b', 'u.s_r', 'é', '', 'u/x', '😀', 'u@v', 'a:b']);
    const password = pick([
      ...['s3cr3t-pw', 'p@ss', 'p:w', 'pw/x', '', 'x y', '😀', '[key hidden]', 'é', AWS, 'a@b'],
    ]);
    const host = pick(['db.example.com:5432/app', 'host', '', '@x', 'h.com']);
    return `${pick(['', 'url: ', '"'])}${scheme}${user}:${password}@${host}`;
  });
  return [...headers, ...bearers, ...addresses];
}

function keyInputs(): string[] {
  const kinds = [
    ...['PRIVATE KEY', 'RSA PRIVATE KEY', 'OPENSSH PRIVATE KEY', 'EC PRIVATE KEY'],
    ...['ENCRYPTED PRIVATE KEY', 'PGP PRIVATE KEY BLOCK', 'CERTIFICATE', 'PUBLIC KEY'],
    ...['rsa PRIVATE KEY', `${'A'.repeat(31)} PRIVATE KEY`],
  ];
  const lines = [
    ...['MIIEowIBAAKCAQEA7', 'q1w2e3r4t5y6u7i8o9p0', 'abc+/=', '', '   ', '  indented  '],
    ...['Proc-Type: 4,ENCRYPTED', 'DEK-Info: AES-256-CBC,0123', 'Comment: by me', 'Version: 1'],
    ...['=AbCd', '!not base64', 'é', 'after text.', '\u00a0', '\ufeff', '# comment', 'x:y'],
    ...['Charset: utf-8\r', 'two words', 'password: hunter2', '4111 1111 1111 1111'],
  ];
  return many(110, () => {
    const kind = pick(kinds);
    const block = [
      ...(random() < 0.2 ? [pick(['before', 'key = "', 'Note: x', ''])] : []),
      ...(random() < 0.75 ? [`${pick(['', '  ', '> ', '"'])}${begin(kind)}`] : []),
      ...many(below(4), () => pick(lines)),
      ...(random() < 0.55
        ? [`${pick(['', '  ', 'abc', '!'])}${end(random() < 0.85 ? kind : pick(kinds))}`]
        : []),
      ...(random() < 0.3 ? [pick(lines)] : []),
      ...(random() < 0.15 ? [begin(pick(kinds)), pick(lines)] : []),
    ];
    return block.join(pick(['\n', '\n', '\n', '\r\n', ' ', '']));
  });
}

/** The last digit that makes a number pass the check of the digits. */
function luhnDigit(body: string): number {
  let sum = 0;
  [...body].reverse().forEach((digit, place) => {
    const value = Number(digit) * (place % 2 === 0 ? 2 : 1);
    sum += value > 9 ? value - 9 : value;
  });
  return (10 - (sum % 10)) % 10;
}

function cardInputs(): string[] {
  const prefixes = [
    ...[
      '4',
      '4',
      '4',
      '51',
      '55',
      '58',
      '59',
      '50',
      '22',
      '27',
      '28',
      '34',
      '37',
      '30',
      '36',
      '38',
    ],
    ...['39', '35', '6011', '6012', '644', '649', '643', '65', '62', '60', '67', '1', '7', '9'],
  ];
  const groupings: ReadonlyArray<readonly number[]> = [
    [4, 4, 4, 4],
    [4, 4, 4, 4, 1],
    [4, 4, 4, 4, 2],
    [4, 4, 4, 4, 3],
    [4, 6, 5],
    [4, 6, 4],
    [4, 4, 4, 1],
    [6, 13],
    [8, 8],
    [],
  ];
  const signs = [' ', ' ', '-', '-', '\u00a0', '\u202f', '  ', '\t', '\u2009', '.', '\n', ''];
  const befores = ['', '', 'card ', '2026 ', '12 ', '1', '1-', '1 ', '.', 'a', '#', '😀', '4111 '];
  const afters = ['', '', ' expires', '.', '.5', ',5', ', 5', ' 1', '1', '-1', ' 12/29', 'a', '.x'];
  return many(200, () => {
    const prefix = pick(prefixes);
    // Mostly the groups that such a card is written in.
    let usual: readonly number[] = pick(groupings.slice(0, 4));
    if (/^3[47]/.test(prefix)) usual = [4, 6, 5];
    if (/^3[0689]/.test(prefix)) usual = [4, 6, 4];
    const shape = random() < 0.75 ? usual : pick(groupings);
    const length =
      shape.length > 0 && random() < 0.85 ? shape.reduce((a, b) => a + b, 0) : 12 + below(9);
    const body = `${prefix}${many(length, () => below(10)).join('')}`.slice(0, length - 1);
    const check = random() < 0.8 ? luhnDigit(body) : (luhnDigit(body) + 1 + below(9)) % 10;
    const digits = `${body}${check}`;
    const sign = random() < 0.75 ? pick([' ', '-', '\u00a0', '\u202f', '']) : pick(signs);
    const parts: string[] = [];
    let from = 0;
    for (const size of shape) {
      if (from >= digits.length) break;
      parts.push(digits.slice(from, from + size));
      from += size;
    }
    if (from < digits.length) parts.push(digits.slice(from));
    const written = parts
      .map((part, at) => (at === 0 ? part : `${random() < 0.93 ? sign : pick(signs)}${part}`))
      .join('');
    return `${pick(befores)}${written}${pick(afters)}`;
  });
}

/** The remainder of the letters and digits of an IBAN, rotated, after division by 97. */
function mod97(text: string): number {
  let rest = 0;
  for (const char of text) {
    for (const digit of String(parseInt(char, 36))) rest = (rest * 10 + Number(digit)) % 97;
  }
  return rest;
}

function iban(country: string, length: number): string {
  const letters = '0123456789012345678901234567890123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ';
  const body = many(length - 4, () => letters[below(letters.length)] ?? '0').join('');
  const check = 98 - mod97(`${body}${country}00`);
  return `${country}${String(check).padStart(2, '0')}${body}`;
}

/** An IBAN of every country that the masker knows, found by asking it, and each written in other ways. */
function accountInputs(): string[] {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';
  const countries: Array<[string, number]> = [];
  for (const first of letters) {
    for (const second of letters) {
      for (let length = 15; length <= 34; length += 1) {
        const number = iban(`${first}${second}`, length);
        if (hideSensitive(number).text === '[account number hidden]') {
          countries.push([`${first}${second}`, length]);
          break;
        }
      }
    }
  }
  const grouped = (number: string, sign: string): string =>
    (number.match(/.{1,4}/g) ?? []).join(sign);
  const known = countries.map(([country, length]) =>
    random() < 0.5 ? iban(country, length) : grouped(iban(country, length), ' '),
  );
  const varied = many(80, () => {
    const [country, length] = pick(countries);
    const wrong = pick([0, 0, 0, 0, -1, 1, 4]);
    let number = iban(country, length + wrong);
    if (random() < 0.1) number = `${number.slice(0, 2)}00${number.slice(4)}`;
    if (random() < 0.05) number = number.toLowerCase();
    const sign = pick(['', ' ', ' ', '\u00a0', '  ', '-', '\u202f']);
    const written = sign === '' ? number : grouped(number, sign);
    const before = pick(['', '', 'pay ', 'IBAN: ', 'x', '1', '_', 'é', '\u00a0', 'AB12 ']);
    const after = pick([
      ...['', '', ' EUR', 'EUR', ' PAID', ' 12', '12', '.', ' X', 'x', ' ABCD EFGH', '\u00a0OK'],
    ]);
    return `${before}${written}${after}`;
  });
  return [...known, ...varied, 'XX82 WEST 1234 5698 7654 32', 'GB82WEST12345698765432GB82'];
}

function idInputs(): string[] {
  const areas = ['000', '001', '123', '665', '666', '667', '899', '900', '999'];
  const around = ['', '', '', 'SSN ', '1', '-', 'x', '1-', ' ', '😀', '123-45-6789'];
  const behind = ['', '', '', '1', '-', '-2', 'x', '.', ' 1', ' ', '123-45-6789'];
  const ssns = many(50, () => {
    const group = pick(['00', '45', '45', '01', '99']);
    const serial = pick(['0000', '6789', '6789', '0001']);
    return `${pick(around)}${pick(areas)}-${group}-${serial}${pick(behind)}`;
  });
  const aadhaars = many(65, () => {
    const sign = pick([' ', ' ', '-', '\u00a0', '', '  ']);
    const other = random() < 0.8 ? sign : pick([' ', '-']);
    const digits = many(12, () => below(10)).join('');
    const first = pick([digits[0] ?? '2', '2', '3', '9', '0', '1']);
    const number = `${first}${digits.slice(1, 4)}${sign}${digits.slice(4, 8)}${other}${digits.slice(8)}`;
    const before = pick(['', '', 'Aadhaar ', '12 ', '1-', '1', ' ', '-', 'a ', '1\u00a0', '1  ']);
    const after = pick(['', '', ' ok', ' 1', '-1', ' x', '1', '.5', ' -1', '\u00a01']);
    return `${before}${number}${after}`;
  });
  return [...ssns, ...aadhaars];
}

/** What the words of a soup are made of. */
const FRAGMENTS = [
  ...NAMES.slice(0, 48),
  ...VALUES,
  ...[':', '=', '"', "'", ' is ', ' ', '\n', '\u00a0', '[', ']', '<', '>', ',', ';', '.', '-', '_'],
  ...[
    '\\',
    '@',
    '://',
    '/',
    '{',
    '}',
    '\u201c',
    '\u201d',
    '😀',
    '💥',
    'é',
    '1',
    '2',
    '4111',
    ' 1111',
  ],
  ...['Bearer ', 'Basic ', 'Authorization', begin('PRIVATE KEY'), end('PRIVATE KEY'), 'eyJ'],
  ...['[key hidden]', '[password hidden]', 'ES91 2100 0418 4502 0005 1332', '2345 6789 0123'],
  ...['the ', 'my ', '  ', '\r\n', '\u200b', '\u202f', 'MIIE', 'a', 'X', 'https://u:', 'redacted'],
];

function soup(count: number, words: number): string[] {
  return many(count, () =>
    many(2 + below(words), () => pick(FRAGMENTS)).join(pick(['', '', ' ', ' '])),
  );
}

/** Where the body of a key is as long as what is looked at for its last line, counted in units of UTF-16. */
function longKeys(): string[] {
  // A sign that is no part of a body: the last line is found past it only while it is looked at.
  const key = (filler: string) =>
    `${begin('PRIVATE KEY')}\n!${filler}\n${end('PRIVATE KEY')}\nafter`;
  // The longest filler with which the last line is still found, and one more: of signs of three bytes in one unit,
  // and of signs of two units.
  const room = 8_000 - 4;
  return [
    key(`${'€'.repeat(500)}${'a'.repeat(room - 500)}`),
    key(`${'😀'.repeat(200)}${'a'.repeat(room - 399)}`),
  ];
}

/** A string as it is written to the file: cut in the start of each shape of a key, so that none is written whole. */
function kept(text: string): string | string[] {
  const shapes =
    /AKIA|ASIA|AGPA|AIDA|AROA|ANPA|gh[pousr]_|github_pat_|xox[baprs]-|[sr]k_|sk-|AIza|eyJ|PRIVATE KEY/g;
  const cuts = [...text.matchAll(shapes)].map((found) => found.index + 2);
  return cuts.length === 0 ? text : [0, ...cuts].map((cut, at) => text.slice(cut, cuts[at]));
}

/** Texts of windows and pictures: values that run over lines, and keys that a window wrapped. */
function pictures(): string[] {
  const body = 'AbCd1234'.repeat(8);
  const line = `token: ${join('gh', 'p_', 'aB3'.repeat(12))}`;
  return [
    [begin('PRIVATE KEY'), ...many(12, () => body)].join('\n'),
    ...[12, 14, 20, 30, 40].map((at) =>
      [line.slice(0, at), line.slice(at), 'then it was saved'].join('\n'),
    ),
    [line.slice(0, 20), line.slice(20, 33), line.slice(33), 'then it was saved'].join('\n'),
    'card 4111 1111 1111 1111 paid',
    'Card  number 4111',
    'Pay\u200b 4111 1111 1111 1111',
    'password:\n\nhunter2',
    'passw\u200bord:   hunter2swordfish\nnext',
    'password:\u0085hunter2',
    'password: abcdefgh\nijklmnop',
    'Password: hunter2swordfish\nSubmit',
    'the password is\n  hunter2  \nsaved',
    'nothing  to\n\nhide\there',
  ];
}

/** Lines of files and outputs, and where those that are shown begin. */
function lineSets(): Array<[string[], number]> {
  const token = join('gh', 'p_', 'A1'.repeat(18));
  const key = [
    begin('PRIVATE KEY'),
    ...many(6, () => 'MIIEvQIBADANBgkqhkiG9w0BAQEFAASC'),
    end('PRIVATE KEY'),
  ];
  const card = ['4111', '1111', '1111', '1111'];
  const sets: Array<[string[], number]> = [
    ...[
      card.join('\n'),
      card.join('\n '),
      `${card.join(' \n')} `,
      card.join('\n\n'),
      card.join('\n\n\n\n'),
      'total 4111  1111  1111  1111',
      '4242\n4242 4242 4242',
    ].map((text): [string[], number] => [['before', ...text.split('\n'), 'after'], 0]),
    [[...card.join('\n\n\n').split('\n'), ...many(12, () => 'line')], 9],
    [[...key, 'done'], 4],
    [[...key.slice(1), 'done'], 3],
    [['Card 4111 1111', '1111 1111 paid', 'Saved to your documents'], 0],
    [[`token: ${token.slice(0, 20)}`, token.slice(20), 'Saved to your documents'], 0],
    [['token:', token.slice(0, 20), token.slice(20)], 0],
    [['password: abcdefgh', 'ijklmnop'], 1],
    [['Password: hunter2swordfish', 'Submit'], 0],
    [
      [
        'The report of the month was sent on Monday',
        'and the numbers of the last quarter were fine',
        'password: hunter2swordfish',
        'press the button to go on',
      ],
      0,
    ],
    [[], 0],
    [['password: x1'], 5],
    [['', '  ', '4111 1111', '', '1111 1111'], 2],
  ];
  const pieces = [
    ...['4111', '1111 1111', 'password:', 'hunter2', 'seed phrase:', 'abandon ability', ''],
    ...['api_key =', 'abc', 'def123456789', '{"password":', '"x1"}', 'the password', 'is 1234'],
    ...['GB82 WEST 1234', '5698 7654 32', '123-45-', '6789', 'Authorization:', 'Bearer', '   '],
    ...['a full line of words here', 'ghp_', 'a1B2'.repeat(9), token.slice(0, 16), '2345 6789'],
  ];
  for (let at = 0; at < 24; at += 1) {
    const lines = many(1 + below(7), () =>
      many(1 + below(2), () => pick(pieces)).join(pick(['', ' '])),
    );
    sets.push([lines, below(lines.length + 1)]);
  }
  return sets;
}

export function maskCases() {
  const inputs = [
    ...new Set([
      ...testInputs(),
      ...edgeInputs(),
      ...namedInputs(),
      ...headerInputs(),
      ...keyInputs(),
      ...cardInputs(),
      ...accountInputs(),
      ...idInputs(),
      ...soup(350, 6),
      ...longKeys(),
    ]),
  ];
  const said = new Map<string, unknown>();
  const cases = inputs.map((input) => {
    const { text, count, hidden } = hideSensitive(input);
    const keeping = hideSensitive(input, { keepLines: true }).text;
    said.set(JSON.stringify(hidden), [hidden, describeHidden(hidden)]);
    return {
      input: kept(input),
      text: kept(text),
      count,
      hidden,
      ...(keeping === text ? {} : { keepingLines: kept(keeping) }),
    };
  });
  return {
    cases,
    said: [...said.values()],
    pictures: pictures().map((text) => [
      kept(text),
      kept(hideJoined(text)),
      kept(hidePicture(text)),
    ]),
    lines: lineSets().map(([lines, from]) => ({
      lines: lines.map(kept),
      from,
      shown: hideLines(lines, from).map(kept),
      split: [...linesOfSplitValues(lines)].sort((a, b) => a - b),
      wrapped: [...linesOfWrappedValues(lines)].sort((a, b) => a - b),
    })),
  };
}
