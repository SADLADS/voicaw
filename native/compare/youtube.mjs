// A stand-in for YouTube's player, for both apps: it does what it's told as YouTube's does, but shows only which video it has and
// whether that plays. In a frame it's told by messages, as today's app does; by itself by calling its functions.
import http from 'node:http';

/** How long its videos are, in seconds. */
export const LASTS = 600;

const page = `<!doctype html><body style="margin:0;overflow:hidden;background:#234;color:#fff;font:bold 28px sans-serif">
<div id="movie_player" style="position:absolute;inset:0;display:flex;align-items:center;justify-content:center"></div><script>
const [, , id] = location.pathname.split('/');
const asked = new URLSearchParams(location.search);
const now = () => performance.now() / 1000;
let is = { id, state: 5, at: Number(asked.get('start')), since: now() };
const at = () => is.at + (is.state === 1 ? now() - is.since : 0);
const player = document.getElementById('movie_player');
const turns = (more) => { is = { ...is, at: at(), since: now(), ...more }; player.textContent = is.id + (is.state === 1 ? ' plays' : ' is still'); };
turns({});
const did = (...what) => { if (window.parent === window) fetch('/did?' + encodeURIComponent(JSON.stringify(what))); };
/** Unless it isn't to start by itself, as a browser may decide. */
const starts = async () => { if (await (await fetch('/may')).text() !== 'no') turns({ state: 1 }); };
const does = {
  playVideo: starts,
  pauseVideo: () => turns({ state: 2 }),
  seekTo: (to) => turns({ at: to }),
  loadVideoById: ({ videoId, startSeconds }) => { turns({ id: videoId, at: startSeconds, state: 5 }); starts(); },
  cueVideoById: ({ videoId, startSeconds }) => turns({ id: videoId, at: startSeconds, state: 5 }),
  mute: () => {}, unMute: () => {}, setVolume: () => {},
};
for (const [name, act] of Object.entries(does)) player[name] = (...given) => { act(...given); did(name, ...given); };
Object.assign(player, { getPlayerState: () => is.state, getCurrentTime: at, getDuration: () => ${LASTS} });
onmousedown = () => did('pressed');
onkeydown = () => did('key');
if (asked.get('autoplay') === '1') starts();
did('opened', location.pathname + location.search);
if (window.parent !== window) {
  let id = null;
  const tells = () => { if (id !== null) parent.postMessage(JSON.stringify({ event: 'infoDelivery', id, info: { currentTime: at(), playerState: is.state, duration: ${LASTS} } }), '*'); };
  onmessage = ({ data }) => { const said = JSON.parse(data); id = said.id; if (said.event === 'command') does[said.func]?.(...said.args); tells(); };
  setInterval(tells, 200);
}
</script>`;

/** `did`: what the native app's player was told, with whatever it was given. `today`: gives a page of today's app this one too. */
export async function standIn(port) {
  const did = [];
  let may = true;
  const server = http.createServer((request, response) => {
    if (request.url.startsWith('/did?')) did.push(JSON.parse(decodeURIComponent(request.url.slice(5))));
    response.writeHead(200, { 'content-type': 'text/html' }).end(request.url === '/may' ? (may ? 'yes' : 'no') : request.url.startsWith('/embed/') ? page : '');
  });
  await new Promise((done, failed) => { server.on('error', failed).listen(port, '127.0.0.1', done); });
  return {
    did,
    /** Whether anything starts. */
    lets: (it) => { may = it; },
    env: { PLAYERS: `http://127.0.0.1:${port}` },
    /** `body`: something else in its place. */
    today: ({ page: of }, body = page) => of.context().route('https://www.youtube-nocookie.com/**', (route) => route.fulfill({ contentType: 'text/html', body })),
    close: () => { server.closeAllConnections(); server.close(); },
  };
}
