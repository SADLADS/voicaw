// A stand-in for a guild's media server (Jellyfin), with a few films and a show, for both apps.
import { execFileSync } from 'node:child_process';
import http from 'node:http';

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
export const LOGIN = { kind: 'jellyfin', username: 'guild', password: 'guildpw' };

/** `url`: what a guild connects to. `breaks(true)`: it answers nothing any more. */
export async function jellyfin(port) {
  const all = [...ITEMS, ...EPISODES];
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
    const item = all.find((one) => url.pathname === `/Users/user/Items/${one.Id}`);
    return item && shown(item);
  };
  const server = http.createServer((request, response) => {
    const url = new URL(request.url, 'http://here');
    const picture = pictures.get(url.pathname.match(/^\/Items\/(\w+)\/Images\/Primary$/)?.[1]);
    if (picture) return response.writeHead(200, { 'content-type': 'image/png' }).end(picture);
    const said = isBroken ? undefined : answers(url);
    response.writeHead(said ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify(said ?? {}));
  });
  await new Promise((done) => { server.listen(port, '127.0.0.1', done); });
  return { url: `http://127.0.0.1:${port}`, breaks: (is) => { isBroken = is; }, close: () => server.close() };
}
