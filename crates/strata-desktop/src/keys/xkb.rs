// SPDX-License-Identifier: MIT

use super::{Backend, Key, Modifiers, Table};

mod accelerator;
mod rules;
mod tables;

#[cfg(target_os = "linux")]
pub fn library_in_use() -> Option<std::path::PathBuf> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    maps.lines()
        .filter_map(|line| line.split_whitespace().nth(5))
        .map(std::path::PathBuf::from)
        .find(|path| is_library(path))
}

/// The images dyld has loaded, in place of Linux's `/proc/self/maps`.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "dyld's loaded-image list has no safe binding")]
pub fn library_in_use() -> Option<std::path::PathBuf> {
    use std::{ffi::CStr, os::unix::ffi::OsStrExt as _};
    // SAFETY: takes no arguments and only reads dyld's image count.
    let count = unsafe { _dyld_image_count() };
    (0..count)
        .filter_map(|index| {
            // SAFETY: `index` is below the count; a null name means the image just unloaded.
            let name = unsafe { _dyld_get_image_name(index) };
            // SAFETY: a non-null name is a NUL-terminated path dyld keeps while the image stays
            // loaded; it is copied before the next call.
            (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_bytes().to_owned())
        })
        .map(|name| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&name)))
        .find(|path| is_library(path))
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "dyld's loaded-image list has no safe binding")]
unsafe extern "C" {
    fn _dyld_image_count() -> u32;
    fn _dyld_get_image_name(index: u32) -> *const std::ffi::c_char;
}

/// The shared library's file name: `libxkbcommon.so.0` on Linux, `libxkbcommon.0.dylib` on macOS.
pub(crate) fn is_library(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.starts_with("libxkbcommon.so")
                || (name.starts_with("libxkbcommon.") && name.ends_with(".dylib"))
        })
}

#[cfg(any(test, feature = "test-support"))]
pub fn library_name(keysym: u32) -> Option<String> {
    let name = xkbcommon::xkb::keysym_get_name(xkbcommon::xkb::Keysym::new(keysym));
    (!name.is_empty()).then_some(name)
}

pub struct Xkb;

impl Backend for Xkb {
    fn key_name(&self, key: Key) -> Option<String> {
        Table.key_name(key).or_else(|| rules::name(key.keysym()))
    }

    fn key_from_name(&self, name: &str) -> Option<Key> {
        Table
            .key_from_name(name)
            .or_else(|| rules::from_name(name).map(Key::from_keysym))
    }

    fn key_to_unicode(&self, key: Key) -> Option<char> {
        Table
            .key_to_unicode(key)
            .or_else(|| rules::to_unicode(key.keysym()))
    }

    fn key_from_unicode(&self, character: char) -> Key {
        Key::from_keysym(rules::from_unicode(character))
    }

    fn key_to_lower(&self, key: Key) -> Key {
        Key::from_keysym(rules::in_other_case(key.keysym(), rules::Case::Lower))
    }

    fn key_to_upper(&self, key: Key) -> Key {
        Key::from_keysym(rules::in_other_case(key.keysym(), rules::Case::Upper))
    }

    fn accelerator_parse(&self, accelerator: &str) -> Option<(Key, Modifiers)> {
        accelerator::parse(accelerator)
    }

    fn accelerator_name(&self, key: Key, modifiers: Modifiers) -> String {
        accelerator::name(key, modifiers)
    }
}

#[cfg(test)]
mod tests;
