use std::path::{Path, PathBuf};

pub(crate) fn detect_mime(path: &Path) -> String {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        _ => "application/octet-stream",
    }
    .to_string()
}

pub fn default_output_for(input: &Path) -> PathBuf {
    let mut out = input.to_path_buf();
    out.set_extension("wav");
    out
}
