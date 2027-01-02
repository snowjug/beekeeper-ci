import { Icon, type IconName } from '@renderer/components/Icon';
import { More } from '@renderer/components/More';
import { SettingsGroup } from '@renderer/components/forms';
import { DESKDIVE_WINDOWS_X64 } from '@shared/hive/engine';
import { modelManifest } from '@shared/models';
import { SPEECH_PACKS, type SpeechPackId } from '@shared/speech/packs';
import { inNativeApp } from '@renderer/lib/nativeApp';

export interface NetworkUse {
  icon: IconName;
  title: string;
  /** The one line that shows. */
  short: string;
  /** Everything about it, behind "More". */
  text: string;
}

function hostsOf(urls: readonly string[]): string {
  const hosts = [...new Set(urls.map((url) => new URL(url).hostname))];
  const last = hosts.at(-1) ?? '';
  return hosts.length > 1 ? `${hosts.slice(0, -1).join(', ')} or ${last}` : last;
}

/** Download hosts of one speech pack, read from the catalogue so the list cannot drift from it. */
function packHosts(id: SpeechPackId): string {
  const { archive, files } = SPEECH_PACKS[id];
  return hostsOf(archive ? [archive.url] : (files ?? []).map((file) => file.url));
}

/**
 * Everything that can touch the network, as PRIVACY.md lists it (a test holds the two to each other: a row of the table that has no entry here fails it). The list is what the page says is all of it,
 * so a service that is not in it is a service that the page tells the user is not used.
 */
export const NETWORK_USES: readonly NetworkUse[] = [
  {
    icon: 'cloud',
    title: 'Weather',
    short: 'Sends the place you ask about.',
    text: 'Open-Meteo (api.open-meteo.com) answers weather questions. Only the place you ask about, or your approximate coordinates, is sent.',
  },
  {
    icon: 'globe',
    title: 'Automatic weather location',
    short: 'Sends your IP address to find your city.',
    text: 'Your IP address goes to an IP lookup service (ipwho.is, geojs.io or ipapi.co) to find your nearest city. Pick a city under General to avoid it.',
  },
  {
    icon: 'book',
    title: 'Dictionary',
    short: 'Sends the word you ask about.',
    text: 'dictionaryapi.dev looks up the word when you ask Beekeeper to define something.',
  },
  {
    icon: 'search',
    title: 'Web search, Translate and websites',
    short: 'Your browser opens the site with your words.',
    text: 'Search, Translate and Visual Search open bing.com in your default browser with what you chose to search for ("Keep questions on this PC" stops a search for words that nothing else understood). "google ..." and "... on youtube" open those sites with what you said, "open github.com" opens the address you say, and "open my browser", when Beekeeper does not know your browser, offers a button that opens bing.com when you press it. Beekeeper sends nothing itself: your browser asks the site.',
  },
  {
    icon: 'download',
    title: 'Voice model download',
    short: 'A one-time download.',
    text: `Once, from ${hostsOf(modelManifest.urls)}. The file is checked against a SHA-256 checksum before it is used.`,
  },
  {
    icon: 'download',
    title: 'Natural voice download',
    short: 'A one-time download.',
    text: `Only when you download the natural voice: once, from ${packHosts('supertonic-3')}. The files are checked against SHA-256 checksums before they are used.`,
  },
  {
    icon: 'download',
    title: 'Whisper speech models',
    short: 'A one-time download.',
    text: `Only when you download Whisper: once, from ${packHosts('whisper-small')}. The files are checked against SHA-256 checksums before they are used. Recognition itself runs on this PC.`,
  },
  {
    icon: 'download',
    title: 'Screen engine download',
    short: 'A one-time download.',
    text: `Only when you download the screen engine: once, from ${hostsOf([DESKDIVE_WINDOWS_X64.artifact.url])}. The file is checked against pinned SHA-256 checksums before it is used, and the engine runs on this PC.`,
  },
  {
    icon: 'sparkle',
    title: 'Azure (optional)',
    short: 'Sends your voice and questions to your Azure.',
    text: 'Only if you add keys and turn it on: your voice goes to your Azure Speech resource, and questions (plus any screen selection you ask about, and the text of one that you translate with "Translate here") to your Azure OpenAI deployment.',
  },
  {
    icon: 'speaker',
    title: 'ElevenLabs (optional)',
    short: 'Sends reply text to ElevenLabs.',
    text: "Only if you add an ElevenLabs key and choose it as the assistant voice: the text of Beekeeper's replies is sent to api.elevenlabs.io to be turned into speech. Your voice is not sent to ElevenLabs.",
  },
  {
    icon: 'mic',
    title: 'Live conversation (optional)',
    short: 'Sends your microphone audio to your service.',
    text: 'Only if you switch on Settings > Voice > "Live conversation", and then while one that you started with the speaker button is on: the sound of your microphone goes to the service that you chose there (Azure OpenAI or one of your language models), which sends speech back. While its answer plays, silence is sent unless you talk over it. For a service in the cloud, "Keep questions on this PC" and a monthly spending limit keep it off.',
  },
  {
    icon: 'cloud',
    title: 'Your own language models (optional)',
    short: 'Sends your question to your model.',
    text: 'Only for a model that you add and turn on under AI: your question, your standing instructions and, for "Ask about this", the circled image (if the model reads images) go to the address that you typed for that model, with your own key; "Translate here" sends the text of your selection alone. A model on this PC keeps them here, and "Keep questions on this PC" keeps them away from a model in the cloud.',
  },
  {
    icon: 'sparkle',
    title: 'Summaries of documents (optional)',
    short: 'Sends the document to your model.',
    text: 'Only if you switch on Settings > Tools > "Summarize documents": the words of the one document that you ask about, with the passwords, card numbers, keys and ID numbers that can be told hidden first, go to the model that would answer you. A model in the cloud gets them only with "Let a cloud model read what you ask about" on as well, "Keep questions on this PC" off, and after your yes for that document.',
  },
  {
    icon: 'sparkle',
    title: 'Rewriting what you copied (optional)',
    short: 'Sends the copied text to your model.',
    text: 'Only if you switch on Settings > Tools > "Rewrite and translate what I copied", and only when you ask: the text of that one copy goes to the model that would answer you. A model in the cloud gets it only with "Let a cloud model read what you ask about" on as well, "Keep questions on this PC" off, and after your yes for that text.',
  },
  {
    icon: 'sparkle',
    title: 'Tasks with several steps (optional)',
    short: 'Sends what a task reads to your model.',
    text: 'What a task reads goes to the model that plans it: your request and the last things you asked, the names of the tools, and what each step returns (names of files and folders, your notes if it listed them, the text of a window, a picture of the screen if you allowed it, and, if you let tasks read a project folder, lines of its files). With a model in the cloud this leaves this PC; "Keep questions on this PC" keeps it here.',
  },
  {
    icon: 'sparkle',
    title: 'Working a workflow out (optional)',
    short: "Sends the workflow's steps to your model.",
    text: 'Only when you press Work it out… on a workflow and say yes in its window: its name, what it is for and each step with what it was given (the text of a note, an address, the words of a search) go to the models that do a task, as your request does. With a model in the cloud this leaves this PC; "Keep questions on this PC" keeps it here. Run sends nothing to a model.',
  },
  {
    icon: 'globe',
    title: 'Reading web pages for a task (optional)',
    short: 'Asks you before each page.',
    text: 'Only if you switch on Settings > AI > "Let tasks read web pages": a task may read the words of one page of the internet at a time, at an address that its language model gave. You are asked before each page, with the whole address in the question, because the address is sent to the site and its path and its query can carry words. Only an https address of a site is read, never one of this PC or of a network, and nothing is sent but the request for the page: no cookie, no sign-in, no referrer. The words of the page go to the model that plans the task, as what any step returns does (with a model in the cloud this leaves this PC); "Keep questions on this PC" does not keep the request for the page away.',
  },
  {
    icon: 'globe',
    title: 'Plug-ins for tasks (optional)',
    short: 'Asks you before each request.',
    text: 'Only if you switch on Settings > AI > "Let tasks use plug-ins", and only for a plug-in that you approved: a task may ask the sites that it names for an answer. You are asked before each request, with the whole address in the question, because the address and the values in it are sent to the site. Only an https address of a site is asked, never one of this PC or of a network, and nothing is sent but the request: no cookie, no sign-in, no referrer. The answer goes to the model that plans the task, as what any step returns does (with a model in the cloud this leaves this PC); "Keep questions on this PC" does not keep the request away.',
  },
  {
    icon: 'folder',
    title: 'Documents on a file server',
    short: 'Windows asks that server for the files.',
    text: 'If Windows keeps your Documents or Desktop folder on a file server (a \\\\server\\share path), a task that looks for files, after you allowed files for it, makes Windows ask that server for the names in the folder and for the file it opens, with the sign-in that Windows adds. "Keep questions on this PC" does not keep that away.',
  },
  {
    icon: 'folder',
    title: 'Exporting or importing a workflow',
    short: 'Moves the file over your network.',
    text: 'If you choose a place on a network share or a mapped network drive in the window of Windows, Windows carries the file of the workflow (its steps and what they were given, as plain text) over your network to or from that server, with the sign-in that Windows adds; a folder that a service such as OneDrive synchronises is uploaded by it. Exporting works in a private session too.',
  },
  {
    icon: 'folder',
    title: 'Folder of a trigger on a share',
    short: 'Watches that folder on the server.',
    text: 'If the folder that you chose for a workflow to be offered at is on a network share or a mapped network drive, Beekeeper watches it and lists the names of its files through Windows, which asks that server with the sign-in that it adds, again after a restart. Only while the offers are on, and never in a private session.',
  },
  {
    icon: 'refresh',
    title: 'Update check',
    short: 'Asks GitHub for a newer version.',
    text: 'Beekeeper asks GitHub Releases whether a newer version exists. Turn off auto-update under Updates to stop background checks.',
  },
  {
    icon: 'globe',
    title: 'Internet checks of the PC doctor (optional)',
    short: 'Asks one Microsoft address, only if you allow it.',
    text: 'Only if you switch on Doctor > "Let the check test the internet too", and then only when you say that the internet does not work: the name www.msftconnecttest.com (the address that Windows itself asks to tell whether it is online) is looked up and one tiny page of it is fetched, and your router is pinged. Microsoft sees this PC\'s internet address and the time, as it does for Windows; nothing that you wrote or that a task read is sent.',
  },
];

/** What the Rust app can send, so far: the entries above that it has, its web search told as it works, and what it alone does. */
const NATIVE_USES: readonly NetworkUse[] = [
  'Weather',
  'Automatic weather location',
  'Dictionary',
  'Web search, Translate and websites',
  'Voice model download',
  'Natural voice download',
  'Whisper speech models',
  'ElevenLabs (optional)',
]
  .flatMap((title) =>
    NETWORK_USES.filter((use) => use.title === title).map((use) => {
      if (title === 'Web search, Translate and websites') {
        return {
          ...use,
          title: 'Web search and websites',
          text: 'Typed "search ..." and typed words that no command understands open bing.com in your default browser; spoken words that no command understands show a Search button first, which opens google.com. "google ..." and "... on youtube" open those sites with your words, and "open github.com" opens that address. Beekeeper sends nothing itself: your browser asks the site.',
        };
      }
      if (title === 'Natural voice download') {
        return {
          ...use,
          text: `Once, from ${packHosts('supertonic-3')}, when you download the natural voice, or on its own when the wake word is on, so that Beekeeper can talk back (cancel or remove it and it stays away). The files are checked against SHA-256 checksums before they are used.`,
        };
      }
      return title === 'Weather'
        ? { ...use, text: `${use.text} With a weather city set, the notch asks every 15 minutes.` }
        : use;
    }),
  )
  .concat(
    {
      icon: 'search',
      title: 'Spoken search',
      short: 'Your browser opens Google with what you said.',
      text: 'When you say a search ("search for ..."): google.com opens with those words (bing.com when you say "bing"), in Chrome when it is installed, else your default browser. While you are still speaking, Chrome may be started with no window so that the page comes at once; none of your words go anywhere then.',
    },
    {
      icon: 'speaker',
      title: 'Song lyrics (optional)',
      short: 'Sends the song’s title and artist to LRCLIB.',
      text: 'Only while Lyrics is on in the notch (off until you turn it on) and something plays: the title and artist of the song go to lrclib.net, with no account or key. Never in a private session.',
    },
    {
      icon: 'cloud',
      title: 'Azure Speech (optional)',
      short: 'Sends your voice or reply text to your Azure.',
      text: 'Only with Settings > AI > "Use Azure Speech" on: your voice goes to your Azure Speech resource when you choose it to hear you, and reply text when you choose it as the assistant voice. Dictation stays on this PC.',
    },
    {
      icon: 'refresh',
      title: 'Update check',
      short: 'Asks GitHub for a newer version.',
      text: 'In a release build: Beekeeper asks GitHub whether a newer version exists and downloads its installer, checked against the SHA-256 that GitHub lists; you choose when to restart. Turn off "Update automatically" under Updates to stop background checks.',
    },
    {
      icon: 'download',
      title: 'Listening model download',
      short: 'A one-time download.',
      text: 'Once, with a Whisper download or when you turn the wake word on: about 57 MB from GitHub Releases, checked against a SHA-256 checksum. It shows your words while you speak; listening runs on this PC.',
    },
    {
      icon: 'download',
      title: 'Model download',
      short: 'A one-time download.',
      text: 'When you choose "On this PC", or on its own, with a notice, for a user of the old app who never chose a model (Settings > AI stops it): about 1.7 GB, once, from Hugging Face (Qwen3) and GitHub Releases (llama.cpp), checked against SHA-256 checksums. It runs on this PC.',
    },
    {
      icon: 'sparkle',
      title: 'Smart answers with your key',
      short: 'Sends your question to your service.',
      text: 'Only with your key or a cloud model that you added: your question, the time, the name of the program in front and your last requests with their answers (not those about your own files or notes) go to that service; never the text you selected. "Ask about this" in Circle to Search also sends the circled picture, and "Translate here" the text of your selection, without what looks like a password, a key or a card number. A model on this PC ("On this PC", or Ollama without its cloud models) and "Keep questions on this PC" keep them here.',
    },
    {
      icon: 'mic',
      title: 'Hearing with your Groq key',
      short: 'Sends your voice to Groq, to hear you better.',
      text: 'Only once a Groq key is saved in Settings > AI: what you say to the bar, when it is a search, a name, a question or anything else that no fixed command reads, is also sent as audio to api.groq.com, whose Whisper hears it better than this PC alone. Never dictation, and never with "Keep questions on this PC", a monthly limit or the preference "Off".',
    },
    {
      icon: 'mic',
      title: 'Live conversation with Gemini',
      short: 'Sends your microphone audio to Google while you talk.',
      text: 'Only once a Gemini key is saved in Settings > AI: a question that no command reads, asked after "Hey Beekeeper", goes on as a conversation with Gemini at generativelanguage.googleapis.com. While it is on, the sound of your microphone (silence while it speaks, unless you talk over it), the date and what came of what it did for you (never your notes, files, clipboard or anything with a secret) go there, and it may search Google for you; on Google\'s free tier, Google may use it to improve its products. It ends when you say bye or press Esc, or after five minutes with nothing said. Never with "Keep questions on this PC", a monthly limit, the preference "Off" or the microphone off.',
    },
  );

/** Everything that can touch the network, in plain words. Anything not listed stays on this PC. */
export function NetworkList() {
  const native = inNativeApp();
  return (
    <SettingsGroup
      title="What can use the internet"
      footer="Everything else happens on this PC."
      more={
        native
          ? 'Everything else, including your notes and dictation, happens on this PC.'
          : 'Everything else, including speech recognition, reading text from the screen and your notes, happens on this PC. What a task reads or sees goes only to the model that you chose to plan it: to a model on this PC it stays here.'
      }
    >
      <ul className="divide-y divide-line">
        {(native ? NATIVE_USES : NETWORK_USES).map((use) => (
          <li key={use.title} className="flex items-start gap-3 px-4 py-3">
            <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-full bg-sunken text-accent-text">
              <Icon name={use.icon} size={16} />
            </span>
            <div className="min-w-0">
              <p className="text-[14px] leading-5 font-medium text-fg">{use.title}</p>
              <p className="mt-0.5 text-[12.5px] leading-[18px] text-fg-muted">{use.short}</p>
              <More about={use.title}>{use.text}</More>
            </div>
          </li>
        ))}
      </ul>
    </SettingsGroup>
  );
}
