// What a login session's user agent (server/sessions.js) says about the device, for Settings →
// Devices. A guess from the browser's own description, good enough to tell your devices apart.

const BROWSERS: [(&[&str], &str); 6] = [
    (&["Edg/", "EdgE/", "EdgA/", "EdgiOS/", "Edge/"], "Edge"),
    (&["OPR/", "Opera"], "Opera"),
    (&["SamsungBrowser/"], "Samsung Internet"),
    (&["Firefox/", "FxiOS/"], "Firefox"),
    (&["Chrome/", "CriOS/"], "Chrome"),
    (&["Safari/"], "Safari"),
];

const SYSTEMS: [(&[&str], &str); 7] = [
    (&["Windows"], "Windows"),
    (&["Android"], "Android"),
    (&["iPhone"], "iPhone"),
    (&["iPad"], "iPad"),
    (&["CrOS"], "ChromeOS"),
    (&["Mac OS X", "Macintosh"], "macOS"),
    (&["Linux"], "Linux"),
];

type Name = Option<&'static str>;

#[derive(Debug, PartialEq)]
pub enum Device {
    AndroidApp,
    /// The desktop app, and the system it's on.
    DesktopApp(Name),
    /// The browser and the system, as far as they can be told.
    Browser {
        name: Name,
        system: Name,
        mobile: bool,
    },
}

fn has_any(user_agent: &str, marks: &[&str]) -> bool {
    marks.iter().any(|mark| user_agent.contains(mark))
}

fn find(list: &[(&[&str], &'static str)], user_agent: &str) -> Name {
    list.iter().find(|(marks, _)| has_any(user_agent, marks)).map(|(_, name)| *name)
}

pub fn describe(user_agent: &str) -> Device {
    let system = find(&SYSTEMS, user_agent);
    // The Android app adds VoicawAndroid/<version> (mobile/capacitor.config.json).
    if user_agent.contains("VoicawAndroid/") {
        Device::AndroidApp
    } else if user_agent.contains("Electron/") {
        Device::DesktopApp(system)
    } else {
        let mobile = has_any(user_agent, &["Mobi", "Android", "iPhone", "iPad"]);
        Device::Browser { name: find(&BROWSERS, user_agent), system, mobile }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEBKIT: &str = "AppleWebKit/537.36 (KHTML, like Gecko)";

    fn browser(name: &'static str, system: &'static str, mobile: bool) -> Device {
        Device::Browser { name: Some(name), system: Some(system), mobile }
    }

    #[test]
    fn names_browsers_and_systems() {
        let windows = format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) {WEBKIT} Chrome/140.0.0.0 Safari/537.36");
        assert_eq!(describe(&windows), browser("Chrome", "Windows", false));
        assert_eq!(describe(&format!("{windows} Edg/140.0.0.0")), browser("Edge", "Windows", false));
        assert_eq!(
            describe("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"),
            browser("Safari", "macOS", false)
        );
        assert_eq!(
            describe("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"),
            browser("Firefox", "Linux", false)
        );
        assert_eq!(
            describe("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"),
            browser("Safari", "iPhone", true)
        );
        assert_eq!(
            describe(&format!(
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) {WEBKIT} Chrome/140.0.0.0 Mobile Safari/537.36"
            )),
            browser("Chrome", "Android", true)
        );
    }

    #[test]
    fn names_our_own_apps() {
        assert_eq!(
            describe(&format!(
                "Mozilla/5.0 (X11; Linux x86_64) {WEBKIT} voicaw/1.0.0 Chrome/138.0.0.0 Electron/37.0.0 Safari/537.36"
            )),
            Device::DesktopApp(Some("Linux"))
        );
        assert_eq!(
            describe(&format!("Mozilla/5.0 (Linux; Android 14; Pixel 8 Build/AP2A; wv) {WEBKIT} Version/4.0 Chrome/140.0.0.0 Mobile Safari/537.36 VoicawAndroid/0.1.0")),
            Device::AndroidApp
        );
    }

    #[test]
    fn copes_with_anything_else() {
        for unknown in ["", "curl/8.0"] {
            assert_eq!(describe(unknown), Device::Browser { name: None, system: None, mobile: false });
        }
    }
}
