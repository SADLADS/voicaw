// Sounds sent as files (docs/uploads.md, Audio files): which files get the player.

// By name, for a file the system gave no type (or apps that sent it as a plain file).
const EXTENSION_TYPES = {
  mp3: 'audio/mpeg',
  wav: 'audio/wav',
  ogg: 'audio/ogg',
  oga: 'audio/ogg',
  opus: 'audio/ogg',
  m4a: 'audio/mp4',
  aac: 'audio/aac',
  flac: 'audio/flac',
  weba: 'audio/webm',
  aif: 'audio/aiff',
  aiff: 'audio/aiff',
};

// Other names systems give the same formats, which not every browser knows.
const ALIASES = {
  'audio/mp3': 'audio/mpeg',
  'audio/x-mp3': 'audio/mpeg',
  'audio/x-mpeg': 'audio/mpeg',
  'audio/x-wav': 'audio/wav',
  'audio/wave': 'audio/wav',
  'audio/vnd.wave': 'audio/wav',
  'audio/x-pn-wav': 'audio/wav',
  'audio/x-m4a': 'audio/mp4',
  'audio/m4a': 'audio/mp4',
  'audio/x-aac': 'audio/aac',
  'audio/x-flac': 'audio/flac',
  'audio/opus': 'audio/ogg',
  'audio/x-aiff': 'audio/aiff',
};

// The type of a sound file, by its type or (without a telling one) its name; null for any other.
export function audioType(type, name) {
  const bare = String(type ?? '').split(';')[0].trim().toLowerCase();
  if (bare.startsWith('audio/')) return ALIASES[bare] ?? bare;
  if (bare && bare !== 'application/octet-stream') return null;
  const extension = /\.([a-z0-9]+)$/i.exec(String(name ?? ''))?.[1].toLowerCase();
  return Object.hasOwn(EXTENSION_TYPES, extension ?? '') ? EXTENSION_TYPES[extension] : null;
}

const playable = new Map(); // type -> whether this browser plays it

// `audioType`, if this browser says it can play that (WMA nowhere, AIFF only in Safari): others
// stay files to download.
export function playableAudioType(type, name) {
  const audio = audioType(type, name);
  if (!audio) return null;
  if (!playable.has(audio)) playable.set(audio, document.createElement('audio').canPlayType(audio) !== '');
  return playable.get(audio) ? audio : null;
}
