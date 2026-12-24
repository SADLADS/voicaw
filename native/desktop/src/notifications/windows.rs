//! Notifications as Windows' toasts, which stay in its notification centre until they're taken down.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel as commands};

use windows::Data::Xml::Dom::{XmlDocument, XmlElement};
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, IInspectable, Result};

use super::{Clicked, Command, Notification};
use crate::{App, Picture, Place};

pub(super) type Commands = Sender<Command>;
type OnClick = Arc<dyn Fn(Clicked) + Send + Sync>;

pub(super) fn channel() -> (Commands, Receiver<Command>) {
    commands()
}

pub(super) fn send(to: &Commands, command: Command) {
    // Fails only when the thread's gone, which it isn't before `Commands` is.
    let _ = to.send(command);
}

struct Shown {
    toast: ToastNotification,
    tag: Option<String>,
    picture: Option<PathBuf>,
}

struct Toasts {
    notifier: ToastNotifier,
    /// Windows reads pictures from files.
    pictures: PathBuf,
    shown: Vec<Shown>,
    /// How many there have been.
    count: u64,
    clicked: OnClick,
}

pub(super) fn run(
    app: &App,
    _: &Place,
    commands: Receiver<Command>,
    clicked: Box<dyn Fn(Clicked) + Send + Sync>,
) {
    // Fails only where it's been done.
    #[allow(unsafe_code)]
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let clicked: OnClick = clicked.into();
    let mut toasts = None;
    for command in commands {
        // Nobody to tell when it doesn't work.
        let _ = match command {
            Command::Show(notification) => show(&mut toasts, app, &clicked, notification),
            Command::Close(tag) => toasts.as_mut().map_or(Ok(()), |toasts| toasts.close(&tag)),
        };
    }
}

fn show(
    toasts: &mut Option<Toasts>,
    app: &App,
    clicked: &OnClick,
    notification: Notification,
) -> Result<()> {
    if toasts.is_none() {
        *toasts = Some(Toasts::new(app, clicked.clone())?);
    }
    toasts.as_mut().map_or(Ok(()), |toasts| toasts.show(notification))
}

impl Toasts {
    fn new(app: &App, clicked: OnClick) -> Result<Self> {
        // Windows shows none from a program it doesn't know.
        windows_registry::CURRENT_USER
            .create(format!(r"Software\Classes\AppUserModelId\{}", app.id))?
            .set_string("DisplayName", &app.name)?;
        let pictures = std::env::temp_dir().join(format!("{}.notifications", app.id));
        // Those of the last time.
        let _ = fs::remove_dir_all(&pictures);
        let notifier =
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&app.id))?;
        Ok(Self { notifier, pictures, shown: Vec::new(), count: 0, clicked })
    }

    fn show(&mut self, notification: Notification) -> Result<()> {
        if let Some(tag) = &notification.tag {
            self.close(tag)?;
        }
        self.count += 1;
        let file = self.pictures.join(format!("{}.png", self.count));
        // Without its picture is better than not at all.
        let picture = notification.picture.as_ref().and_then(|picture| {
            fs::create_dir_all(&self.pictures).ok()?;
            write(picture, &file).ok()?;
            Some(file)
        });
        let toast = ToastNotification::CreateToastNotification(&document(
            &notification.title,
            &notification.body,
            picture.as_deref(),
        )?)?;
        let (clicked, opens) = (self.clicked.clone(), notification.opens);
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, _| {
                clicked(Clicked { opens: opens.clone(), token: None });
                Ok(())
            },
        ))?;
        self.notifier.Show(&toast)?;
        self.shown.push(Shown { toast, tag: notification.tag, picture });
        self.forget_oldest();
        Ok(())
    }

    fn close(&mut self, tag: &str) -> Result<()> {
        let there = self.shown.iter().position(|shown| shown.tag.as_deref() == Some(tag));
        let Some(there) = there else { return Ok(()) };
        let shown = self.shown.remove(there);
        if let Some(picture) = shown.picture {
            let _ = fs::remove_file(picture);
        }
        self.notifier.Hide(&shown.toast)
    }

    /// Windows doesn't say when one is cleared from its notification centre, and keeps no more than this.
    fn forget_oldest(&mut self) {
        const KEPT: usize = 20;
        while self.shown.len() > KEPT {
            if let Some(picture) = self.shown.remove(0).picture {
                let _ = fs::remove_file(picture);
            }
        }
    }
}

fn write(picture: &Picture, file: &Path) -> std::result::Result<(), png::EncodingError> {
    let file = BufWriter::new(File::create(file)?);
    let mut encoder = png::Encoder::new(file, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&picture.pixels)
}

fn document(title: &str, body: &str, picture: Option<&Path>) -> Result<XmlDocument> {
    let document = XmlDocument::new()?;
    let element = |name: &str, attributes: &[(&str, &str)]| -> Result<XmlElement> {
        let element = document.CreateElement(&name.into())?;
        for (name, value) in attributes {
            element.SetAttribute(&(*name).into(), &(*value).into())?;
        }
        Ok(element)
    };
    let toast = element("toast", &[])?;
    let visual = element("visual", &[])?;
    let binding = element("binding", &[("template", "ToastGeneric")])?;
    for text in [title, body] {
        let line = element("text", &[])?;
        line.SetInnerText(&text.into())?;
        binding.AppendChild(&line)?;
    }
    if let Some(picture) = picture {
        let source = picture.to_string_lossy();
        let picture =
            element("image", &[("placement", "appLogoOverride"), ("src", source.as_ref())])?;
        binding.AppendChild(&picture)?;
    }
    visual.AppendChild(&binding)?;
    toast.AppendChild(&visual)?;
    toast.AppendChild(&element("audio", &[("silent", "true")])?)?;
    document.AppendChild(&toast)?;
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many Windows says there are from this app.
    fn there(app: &App) -> Result<u32> {
        ToastNotificationManager::History()?.GetHistoryWithId(&HSTRING::from(&app.id))?.Size()
    }

    #[test]
    fn shows_one_about_each_thing_and_takes_it_down() -> Result<()> {
        let app = App { id: "com.voicaw.test".into(), name: "Voicaw <test>".into() };
        let mut toasts = Toasts::new(&app, Arc::new(|_| {}))?;
        let picture = Picture { width: 2, height: 2, pixels: vec![200; 16] };
        let notification = |body: &str| Notification {
            tag: Some("chat".into()),
            title: "Someone & <b>".into(),
            body: body.into(),
            picture: Some(picture.clone()),
            opens: "/".into(),
            open_label: "Open".into(),
        };
        let settled = |wanted| {
            (0..50).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                there(&app).is_ok_and(|there| there == wanted)
            })
        };
        toasts.show(notification("one"))?;
        assert!(settled(1), "{:?}", there(&app));
        toasts.show(notification("two"))?;
        assert!(settled(1), "{:?}", there(&app));
        assert_eq!(fs::read_dir(&toasts.pictures)?.count(), 1);
        toasts.close("chat")?;
        assert!(settled(0), "{:?}", there(&app));
        assert_eq!(fs::read_dir(&toasts.pictures)?.count(), 0);
        Ok(())
    }
}
