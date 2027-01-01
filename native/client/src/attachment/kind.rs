//! What a file is, going by its name: a browser says so of each it's given, a system's file dialog doesn't
//! (`fileTypeFromName.js`).

/// Those of a book and a PDF, which have readers.
pub const BOOK: &str = "application/epub+zip";
pub const PDF: &str = "application/pdf";

/// The end of its name after the last dot is this one.
pub(super) fn ends(name: &str, ending: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, it)| it.eq_ignore_ascii_case(ending))
}

/// Whether it's a book, by its type or its name: some systems give those none.
pub fn is_book(kind: &str, name: &str) -> bool {
    kind == BOOK || ends(name, "epub")
}

pub fn is_pdf(kind: &str, name: &str) -> bool {
    kind == PDF || ends(name, "pdf")
}

/// Whether it's a sound that's played in its message (`audioFile.js`): by its type, or its name when that says nothing.
/// Those that today's app can't play in Chrome are files here too, so that both show the same.
pub fn is_sound(kind: &str, name: &str) -> bool {
    let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    if kind.is_empty() || kind == "application/octet-stream" {
        let endings = ["mp3", "wav", "ogg", "oga", "opus", "m4a", "aac", "flac", "weba"];
        return endings.iter().any(|ending| ends(name, ending));
    }
    // Not a playlist, which Chrome would take but then can't play.
    kind.strip_prefix("audio/").is_some_and(|kind| {
        matches!(
            kind,
            "mpeg"
                | "mp3"
                | "x-mp3"
                | "x-mpeg"
                | "mp4"
                | "m4a"
                | "x-m4a"
                | "aac"
                | "x-aac"
                | "wav"
                | "x-wav"
                | "wave"
                | "vnd.wave"
                | "x-pn-wav"
                | "ogg"
                | "opus"
                | "flac"
                | "x-flac"
                | "webm"
                | "matroska"
                | "x-matroska"
        )
    })
}

/// As Chrome names them (`compare/attaching.mjs`), of the types that whoever gets one keeps (`address.rs`). All others
/// come as a file whatever is said, so they're said to be that.
pub fn kind_of(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    match ending.as_deref().unwrap_or_default() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" | "pjpeg" | "pjp" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" | "qt" => "video/quicktime",
        "mkv" => "video/matroska",
        "avi" => "video/vnd.avi",
        "ogv" | "ogm" => "video/ogg",
        "mpg" | "mpeg" => "video/mpeg",
        "3gp" => "video/3gpp",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/x-m4a",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "aif" | "aiff" => "audio/x-aiff",
        "wma" => "audio/x-ms-wma",
        "weba" => "audio/webm",
        "mid" | "midi" => "audio/midi",
        "epub" => BOOK,
        "pdf" => PDF,
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "tar" => "application/x-tar",
        "txt" | "text" => "text/plain",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_told_by_their_types_or_else_their_names() {
        for kind in ["audio/mpeg", "audio/x-wav", "AUDIO/MP4; codecs=mp4a", "audio/opus"] {
            assert!(is_sound(kind, "it"), "{kind}");
        }
        for name in ["a.mp3", "a.b.OPUS", "a.flac", "a.weba"] {
            assert!(is_sound("application/octet-stream", name) && is_sound("", name), "{name}");
        }
        for (kind, name) in [
            ("audio/x-ms-wma", "a.wma"),
            ("audio/aiff", "a.aiff"),
            ("audio/midi", "a.mid"),
            ("audio/x-ogg", "a.ogg"),
            ("audio/mpegurl", "a.m3u8"),
            ("video/mp4", "a.mp3"),
            ("text/plain", "a.wav"),
            ("", "mp3"),
            ("", "a.zip"),
        ] {
            assert!(!is_sound(kind, name), "{kind} {name}");
        }
    }
}
