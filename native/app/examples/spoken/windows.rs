// Calls to Windows, with nothing of ours but what they copy.
#![allow(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetUBound};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    TextUnit_Word, TreeScope_Children, TreeScope_Descendants, UIA_EditControlTypeId,
    UIA_NamePropertyId, UIA_ProcessIdPropertyId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::core::{BSTR, Error, HRESULT, Result};

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn say(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

fn wrong(what: &str) -> Error {
    // E_FAIL.
    Error::new(HRESULT(0x8000_4005_u32 as i32), what)
}

fn same(what: &str, ours: &str, wanted: &str) -> Result<()> {
    if ours != wanted {
        return Err(wrong(&format!("{what}: {ours:?}, not {wanted:?}")));
    }
    say(&format!("ok: {what}"));
    Ok(())
}

fn until<T>(what: &str, there: impl Fn() -> Option<T>) -> Result<T> {
    for _ in 0..100 {
        if let Some(found) = there() {
            return Ok(found);
        }
        sleep(Duration::from_millis(100));
    }
    Err(wrong(&format!("not after 10 seconds: {what}")))
}

pub fn check() -> Result<()> {
    let texts = env::temp_dir().join("spoken.json");
    fs::write(&texts, "[]")?;
    let app = env::current_exe()?.with_file_name("box.exe");
    let app = Running(Command::new(app).arg(texts).stdout(Stdio::null()).spawn()?);
    // SAFETY: all of it takes and gives values that look after themselves, but for the one array, which is freed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let windows: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let ours = (app.0.id() as i32).into();
        let ours = windows.CreatePropertyCondition(UIA_ProcessIdPropertyId, &ours)?;
        let named = BSTR::from("Message").into();
        let named = windows.CreatePropertyCondition(UIA_NamePropertyId, &named)?;
        let desktop = windows.GetRootElement()?;
        let window = until("a window", || desktop.FindFirst(TreeScope_Children, &ours).ok())?;
        let field: IUIAutomationElement =
            until("the box", || window.FindFirst(TreeScope_Descendants, &named).ok())?;
        if field.CurrentControlType()? != UIA_EditControlTypeId {
            return Err(wrong("it isn't a text field"));
        }
        let value: IUIAutomationValuePattern = field.GetCurrentPatternAs(UIA_ValuePatternId)?;
        let text: IUIAutomationTextPattern = field.GetCurrentPatternAs(UIA_TextPatternId)?;
        let written = || Some(text.DocumentRange().ok()?.GetText(-1).ok()?.to_string());

        // As a program that listens to speech writes.
        value.SetValue(&BSTR::from("Hi <@7>, one two"))?;
        let wanted = "Hi @Ann Smith, one two";
        until("the text", || written().filter(|text| text.trim() == wanted))?;
        say("ok: the text");
        same("its value", value.CurrentValue()?.to_string().trim(), wanted)?;

        // A word at a time, as Narrator goes.
        let range = text.DocumentRange()?;
        range.MoveEndpointByRange(
            TextPatternRangeEndpoint_End,
            &range,
            TextPatternRangeEndpoint_Start,
        )?;
        range.ExpandToEnclosingUnit(TextUnit_Word)?;
        let mut words = vec![range.GetText(-1)?.to_string()];
        while words.last().is_some_and(|word| word.trim() != "one") {
            if range.Move(TextUnit_Word, 1)? != 1 || words.len() > 20 {
                return Err(wrong(&format!("no \"one\" in {words:?}")));
            }
            words.push(range.GetText(-1)?.to_string());
        }
        say(&format!("ok: its words, {words:?}"));

        range.Select()?;
        let selected = || {
            let ranges = text.GetSelection().ok()?;
            let one = (ranges.Length().ok()? == 1).then(|| ranges.GetElement(0))?;
            Some(one.ok()?.GetText(-1).ok()?.to_string()).filter(|text| !text.is_empty())
        };
        let selected = until("the selection", selected)?;
        same("the selection", selected.trim(), "one")?;

        // Four numbers for each row it's on.
        let places = range.GetBoundingRectangles()?;
        let last = SafeArrayGetUBound(places, 1);
        SafeArrayDestroy(places)?;
        if last? != 3 {
            return Err(wrong("where a word is"));
        }
        say("ok: where a word is");
    }
    Ok(())
}
