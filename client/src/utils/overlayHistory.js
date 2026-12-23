// The history entries of what's shown over the page and closed by Back (menus, panels, viewers:
// hooks/useBackCloses.js, ImageViewerProvider, ReaderProvider). Each is an entry over the same
// URL that keeps the router's state (and that of the ones under it), marked with its own token.

// How many such entries are stacked over the page's own (`history.state[OVERLAYS]`), so going
// back from the chat to the list (useSwipePanes) can go past them in one step, closing them.
export const OVERLAYS = 'voicawOverlays';
const STACK = 'voicawOverlayStack'; // theirs, [mark, token] each, the top one last

let nextToken = 1;
export const newToken = () => nextToken++;

const closed = new Set(); // tokens of ones closed some other way than Back, their entries left
let settling = null; // what to do on the popstate of our own settleReplaced, seen by no one else

// How many entries on top belong to something already closed.
export function closedOnTop() {
  const stack = window.history.state?.[STACK] ?? [];
  let count = 0;
  while (count < stack.length && closed.has(stack[stack.length - 1 - count][1])) count += 1;
  return count;
}

// Adds an entry marked `mark`, or takes over that of one just closed (a panel swapped for
// another, a menu whose item opens something).
export function pushOverlay(mark, token) {
  const state = { ...window.history.state };
  const stack = [...(state[STACK] ?? [])];
  const reuse = closedOnTop() > 0;
  if (reuse) {
    const [oldMark] = stack.pop();
    const under = stack.filter(([each]) => each === oldMark).at(-1);
    if (under) state[oldMark] = under[1];
    else delete state[oldMark];
  }
  const next = { ...state, [mark]: token, [STACK]: [...stack, [mark, token]], [OVERLAYS]: stack.length + 1 };
  if (reuse) window.history.replaceState(next, '');
  else window.history.pushState(next, '');
}

// How long a closed one's entry stays before it's taken out. A tap outside the emoji panel
// closes it on mousedown, and the click that follows may open the + panel (which then takes the
// entry over) or go to the list (useSwipePanes goes back past the entry): either must find
// history as it was, not with a back already on its way.
const CLOSE_DELAY_MS = 400;
let timer = 0;

// It closed: its entry is taken out in a moment, or, if something else is over it by then (its
// menu item opened a thread, Settings...), gone past when Back lands on it.
export function overlayClosed(token) {
  closed.add(token);
  clearTimeout(timer);
  timer = setTimeout(() => {
    const count = closedOnTop();
    if (count) window.history.go(-count);
  }, CLOSE_DELAY_MS);
}

// The router just replaced the entry of something shown over a page (a menu's Message goes to
// another chat), `count` of them being stacked there: the page it was over would still be under
// the new one. Goes back past them and puts the new page there instead, without anyone seeing
// the step back. The entry keeps its phone pane mark (`paneMark`, useSwipePanes) if it has one.
export function settleReplaced(count, paneMark) {
  setTimeout(() => {
    const { state } = window.history;
    const { href } = window.location;
    const settle = () => {
      const kept = window.history.state?.[paneMark];
      window.history.replaceState(kept ? { ...state, [paneMark]: kept } : state, '', href);
    };
    settling = settle;
    setTimeout(() => { if (settling === settle) settling = null; }, 1000); // it never came
    window.history.go(-count);
  }, 0);
}

// Capturing, and added before anything else listens (on import), so it comes first.
globalThis.window?.addEventListener('popstate', (e) => {
  if (settling) {
    e.stopImmediatePropagation();
    const settle = settling;
    settling = null;
    settle();
    return;
  }
  const count = closedOnTop();
  if (count) window.history.go(-count);
}, true);
