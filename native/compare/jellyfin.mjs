// A stand-in for a guild's media server (Jellyfin), with a few films and a show, for both apps.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const LONG_NAME = 'The Remarkably Long Journey of the Very Small Snail Across the Enormous Garden';
const ticks = (seconds) => seconds * 10_000_000;
/** As it lists them. Those without a colour have no picture. */
export const ITEMS = [
  { Id: 'film', Type: 'Movie', Name: 'Clouds', ProductionYear: 1999, RunTimeTicks: ticks(5400), colour: '#2a6' },
  { Id: 'show', Type: 'Series', Name: 'Weather', ProductionYear: 2004, colour: '#a52' },
  { Id: 'long', Type: 'Movie', Name: LONG_NAME, ProductionYear: 2011, RunTimeTicks: ticks(600) },
  { Id: 'song', Type: 'MusicVideo', Name: 'Rain', RunTimeTicks: ticks(200), colour: '#36c' },
];
export const EPISODES = [['Pilot', 1, 1], ['The Storm', 1, 2], ['Snow', 2, 1]].map(([Name, season, episode], at) => ({
  Id: `episode${at + 1}`, Type: 'Episode', Name, SeriesName: 'Weather', ParentIndexNumber: season, IndexNumber: episode, RunTimeTicks: ticks(1500), colour: '#657',
}));
/** Two that can be watched (`plays`): one as it is, one converted, in pieces of 3 seconds. No search finds them. */
export const GREY = [['plain', 'As it is'], ['turned', 'Converted']].map(([Id, Name]) => ({ Id, Type: 'Movie', Name, ProductionYear: 2020, RunTimeTicks: ticks(60) }));
/** Which second of them is on, over and over in 30, as they get brighter: from how bright they are, 0 to 255. */
export const second = (grey) => (Math.round(grey / 8) + 29) % 30;
export const LOGIN = { kind: 'jellyfin', username: 'guild', password: 'guildpw' };

/** Both of those: a minute, with a tone. */
function films() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-jellyfin-'));
  const grey = '8*(1+mod(floor(T),30))';
  const make = (...how) => execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', ...how], { cwd: folder });
  make('-f', 'lavfi', '-i', `color=black:s=16x10:r=25:d=60,format=gbrp,geq=r='${grey}':g='${grey}':b='${grey}',scale=640:360:flags=neighbor:out_color_matrix=bt601:out_range=tv,format=yuv420p`,
    '-f', 'lavfi', '-i', 'sine=frequency=440:duration=60', '-c:v', 'libx264', '-preset', 'veryfast', '-g', '75', '-c:a', 'aac', '-movflags', '+faststart', 'plain.mp4');
  make('-i', 'plain.mp4', '-c', 'copy', '-f', 'hls', '-hls_time', '3', '-hls_playlist_type', 'vod', '-hls_segment_filename', '%d.ts', 'main.m3u8');
  const read = (name) => { try { return readFileSync(join(folder, name)); } catch { return null; } };
  return { read, close: () => rmSync(folder, { recursive: true, force: true }) };
}

/** `url`: what a guild connects to. `breaks(true)`: it answers nothing any more; `'films'`: only no file
 * of a film; `'playing'`: only not how one's played. `gave`: which of its films' files, to whom. */
export async function jellyfin(port, { plays = false } = {}) {
  const all = [...ITEMS, ...EPISODES, ...GREY];
  const files = plays ? films() : null;
  const gave = [];
  /** A film's file, or part of it. */
  const gives = (request, response, name) => {
    const file = files?.read(name);
    if (!file || (isBroken && isBroken !== 'playing')) return response.writeHead(404).end();
    gave.push([name, request.headers['user-agent']]);
    const head = { 'access-control-allow-origin': '*', 'accept-ranges': 'bytes', 'content-type': { mp4: 'video/mp4', ts: 'video/mp2t', m3u8: 'application/vnd.apple.mpegurl' }[name.split('.')[1]] };
    const [, from, to] = request.headers.range?.match(/^bytes=(\d+)-(\d*)$/) ?? [];
    if (from === undefined) return response.writeHead(200, { ...head, 'content-length': file.length }).end(file);
    const end = Math.min(file.length - 1, to === '' ? Infinity : Number(to));
    return response.writeHead(206, { ...head, 'content-length': end - from + 1, 'content-range': `bytes ${from}-${end}/${file.length}` }).end(file.subarray(Number(from), end + 1));
  };
  const pictures = new Map(all.filter((one) => one.colour).map((one) => {
    const size = one.Type === 'Episode' ? '320x180' : '120x180';
    return [one.Id, execFileSync('convert', ['-size', size, `gradient:${one.colour}-white`, 'png:-'])];
  }));
  const shown = ({ colour, ...item }) => ({ ...item, ImageTags: colour ? { Primary: 'tag' } : {} });
  let isBroken = false;
  const answers = (url) => {
    const [, first, id, last] = url.pathname.split('/');
    if (url.pathname === '/System/Info/Public') return { Id: 'here', ProductName: 'Jellyfin Server', ServerName: 'Films', Version: '10.10.7' };
    if (url.pathname === '/Users/AuthenticateByName') return { AccessToken: 'token', User: { Id: 'user', Name: 'guild', Policy: { IsAdministrator: false } } };
    if (url.pathname === '/Items') {
      const words = url.searchParams.get('SearchTerm').toLowerCase();
      return { Items: words === 'nothing' ? [] : ITEMS.map(shown) };
    }
    if (first === 'Shows' && last === 'Episodes') return { Items: id === 'show' ? EPISODES.map(shown) : [] };
    if (last === 'PlaybackInfo') {
      return { PlaySessionId: 'session', MediaSources: [id === 'plain' ? { Id: id, SupportsDirectPlay: true } : { Id: id, SupportsDirectPlay: false, TranscodingUrl: '/videos/turned/master.m3u8?api_key=token' }] };
    }
    const item = all.find((one) => url.pathname === `/Users/user/Items/${one.Id}`);
    return item && shown(item);
  };
  const server = http.createServer((request, response) => {
    const url = new URL(request.url, 'http://here');
    const picture = pictures.get(url.pathname.match(/^\/Items\/(\w+)\/Images\/Primary$/)?.[1]);
    if (picture) return response.writeHead(200, { 'content-type': 'image/png' }).end(picture);
    if (url.pathname === '/Videos/plain/stream') return gives(request, response, 'plain.mp4');
    if (url.pathname === '/videos/turned/master.m3u8') return response.writeHead(200, { 'access-control-allow-origin': '*', 'content-type': 'application/vnd.apple.mpegurl' }).end('#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360\nmain.m3u8?api_key=token\n');
    if (url.pathname.startsWith('/videos/turned/')) return gives(request, response, url.pathname.split('/')[3]);
    const isMute = isBroken === true || (isBroken === 'playing' && url.pathname.endsWith('/PlaybackInfo'));
    const said = isMute ? undefined : answers(url);
    response.writeHead(said ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify(said ?? {}));
  });
  await new Promise((done) => { server.listen(port, '127.0.0.1', done); });
  return { url: `http://127.0.0.1:${port}`, breaks: (is) => { isBroken = is; }, gave, close: () => { server.close(); files?.close(); } };
}
