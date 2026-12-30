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
