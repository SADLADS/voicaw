//! What there is to share.

use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, MapState, Window};

use super::{Names, Result, Server};
use crate::{Id, Source};

/// Nobody has a longer title, nor more windows.
const MOST: u32 = 4096;
/// `NormalState`: neither minimised nor withdrawn (ICCCM 4.1.3.1).
const NORMAL: u32 = 1;

/// Screens, the main one first, then windows, the ones in front first. Not this program's own.
pub fn sources() -> Vec<Source> {
    // Without X11 there are none.
    Server::connect().and_then(|server| server.sources()).unwrap_or_default()
}

impl Server {
    /// The main one first.
    pub(super) fn screens(&self) -> Result<Vec<MonitorInfo>> {
        let mut screens = self.x.randr_get_monitors(self.root, true)?.reply()?.monitors;
        screens.sort_by_key(|it| !it.primary);
        Ok(screens)
    }

    fn sources(&self) -> Result<Vec<Source>> {
        let names = Names::new(&self.x)?.reply()?;
        let screens = self.screens()?.into_iter().map(|it| Source {
            id: Id::Screen(it.name as isize),
            name: String::new(),
            process: 0,
        });
        // One that's been closed meanwhile can't be asked.
        let windows = self.windows(&names)?;
        let windows = windows.into_iter().filter_map(|it| self.window(it, &names).ok().flatten());
        Ok(screens.chain(windows).collect())
    }

    /// The ones in front first.
    fn windows(&self, names: &Names) -> Result<Vec<Window>> {
        for list in [names._NET_CLIENT_LIST_STACKING, names._NET_CLIENT_LIST] {
            let mut windows = self.numbers(self.root, list, AtomEnum::WINDOW.into())?;
            if !windows.is_empty() {
                windows.reverse();
                return Ok(windows);
            }
        }
        // Without a window manager they're all on the screen itself.
        let mut windows = self.x.query_tree(self.root)?.reply()?.children;
        windows.reverse();
        Ok(windows)
    }

    /// Only if it's one a person would call a window.
    fn window(&self, window: Window, names: &Names) -> Result<Option<Source>> {
        let about = self.x.get_window_attributes(window)?.reply()?;
        let state = self.numbers(window, names.WM_STATE, names.WM_STATE)?;
        let is_shown = about.map_state == MapState::VIEWABLE && !about.override_redirect;
        if !is_shown || state.first().is_some_and(|it| *it != NORMAL) {
            return Ok(None);
        }
        // The desktop itself, its panels and the like.
        let kinds = self.numbers(window, names._NET_WM_WINDOW_TYPE, AtomEnum::ATOM.into())?;
        let ordinary = [names._NET_WM_WINDOW_TYPE_NORMAL, names._NET_WM_WINDOW_TYPE_DIALOG];
        if !kinds.is_empty() && !kinds.iter().any(|it| ordinary.contains(it)) {
            return Ok(None);
        }
        let process = self.numbers(window, names._NET_WM_PID, AtomEnum::CARDINAL.into())?;
        let process = process.first().copied().unwrap_or(0);
        if process == std::process::id() {
            return Ok(None);
        }
        let name = self.name(window, names)?;
        let id = Id::Window(window as isize);
        Ok((!name.trim().is_empty()).then_some(Source { id, name, process }))
    }

    fn name(&self, window: Window, names: &Names) -> Result<String> {
        let asked = [
            (names._NET_WM_NAME, names.UTF8_STRING),
            (AtomEnum::WM_NAME.into(), Atom::from(AtomEnum::ANY)),
        ];
        for (name, kind) in asked {
            let it = self.x.get_property(false, window, name, kind, 0, MOST)?.reply()?;
            if it.value.is_empty() {
                continue;
            }
            // Old programs' are Latin-1, whose letters have the same numbers.
            let is_old = it.type_ == u32::from(AtomEnum::STRING);
            return Ok(match String::from_utf8(it.value) {
                Ok(name) => name,
                Err(other) if is_old => other.into_bytes().into_iter().map(char::from).collect(),
                Err(other) => String::from_utf8_lossy(other.as_bytes()).into_owned(),
            });
        }
        Ok(String::new())
    }

    fn numbers(&self, window: Window, name: Atom, kind: Atom) -> Result<Vec<u32>> {
        let it = self.x.get_property(false, window, name, kind, 0, MOST)?.reply()?;
        Ok(it.value32().into_iter().flatten().collect())
    }
}
