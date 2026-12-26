// SPDX-License-Identifier: MIT

//! Content types as Strata compares them: MIME types on every system.
//!
//! GIO names them by MIME type on Linux and by Uniform Type Identifier (`public.png`) on macOS,
//! where its type checks, descriptions and application lookups answer only for UTIs. Types GIO
//! reports go through [`from_gio`]; types handed to GIO go through these wrappers, which on
//! Linux are GIO's own calls.

/// The MIME type of a type GIO reported.
#[cfg(not(target_os = "macos"))]
pub fn from_gio(content_type: &str) -> String {
    content_type.to_owned()
}

/// The MIME type of a type GIO reported. A type without one is `application/octet-stream`,
/// except text, which macOS names only by family (`text/*`).
#[cfg(target_os = "macos")]
pub fn from_gio(content_type: &str) -> String {
    if !is_uti(content_type) {
        return content_type.to_owned();
    }
    match gio::content_type_get_mime_type(content_type) {
        Some(mime) if !mime.ends_with("/*") && mime != OCTET_STREAM => mime.to_string(),
        _ if gio::content_type_is_a(content_type, "public.text") => "text/plain".to_owned(),
        _ => OCTET_STREAM.to_owned(),
    }
}

/// The type GIO knows for a MIME type.
#[cfg(not(target_os = "macos"))]
pub fn to_gio(content_type: &str) -> String {
    content_type.to_owned()
}

/// The UTI for a MIME type; a type macOS does not know stays as it is.
#[cfg(target_os = "macos")]
pub fn to_gio(content_type: &str) -> String {
    if is_uti(content_type) {
        return content_type.to_owned();
    }
    gio::content_type_from_mime_type(content_type)
        .map_or_else(|| content_type.to_owned(), |uti| uti.to_string())
}

#[cfg(target_os = "macos")]
const OCTET_STREAM: &str = "application/octet-stream";

/// UTIs are reverse-DNS names (`public.png`, `dyn.a…`); MIME types have a slash.
#[cfg(target_os = "macos")]
fn is_uti(content_type: &str) -> bool {
    !content_type.contains('/')
}

pub fn is_a(content_type: &str, supertype: &str) -> bool {
    gio::content_type_is_a(&to_gio(content_type), &to_gio(supertype))
}

pub fn equals(left: &str, right: &str) -> bool {
    gio::content_type_equals(&to_gio(left), &to_gio(right))
}

pub fn description(content_type: &str) -> String {
    gio::content_type_get_description(&to_gio(content_type)).to_string()
}

pub fn default_app(content_type: &str, must_support_uris: bool) -> Option<gio::AppInfo> {
    gio::AppInfo::default_for_type(&to_gio(content_type), must_support_uris)
}

pub fn apps(content_type: &str) -> Vec<gio::AppInfo> {
    gio::AppInfo::all_for_type(&to_gio(content_type))
}

pub fn set_default_app(app: &gio::AppInfo, content_type: &str) -> Result<(), glib::Error> {
    use gio::prelude::AppInfoExt;
    app.set_as_default_for_type(&to_gio(content_type))
}

/// Whether a folder of this name is a macOS package (an `.app`, a Photos library, an `.rtfd`),
/// which opens as one item rather than as a folder, as in Finder.
#[cfg(target_os = "macos")]
pub fn is_package(name: &std::ffi::OsStr) -> bool {
    let (guessed, _) = gio::content_type_guess(Some(std::path::Path::new(name)), None::<&[u8]>);
    gio::content_type_is_a(&guessed, "com.apple.package")
}

/// Linux has no packages: every folder is a folder.
#[cfg(not(target_os = "macos"))]
pub fn is_package(_name: &std::ffi::OsStr) -> bool {
    false
}

#[cfg(test)]
mod tests;
