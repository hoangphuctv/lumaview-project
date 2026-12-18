use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::OnceLock;

use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send};
use winit::event_loop::EventLoopProxy;

use crate::AppEvent;

static OPEN_PROXY: OnceLock<EventLoopProxy<AppEvent>> = OnceLock::new();

unsafe fn nsstring_to_string(ns_string: *mut AnyObject) -> Option<String> {
    if ns_string.is_null() {
        return None;
    }
    let utf8: *const std::os::raw::c_char = unsafe { msg_send![ns_string, UTF8String] };
    if utf8.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(utf8) }
        .to_str()
        .ok()
        .map(ToOwned::to_owned)
}

unsafe fn url_to_path(url: *mut AnyObject) -> Option<PathBuf> {
    if url.is_null() {
        return None;
    }
    let is_file_url: bool = unsafe { msg_send![url, isFileURL] };
    if !is_file_url {
        return None;
    }
    let path: *mut AnyObject = unsafe { msg_send![url, path] };
    unsafe { nsstring_to_string(path) }.map(PathBuf::from)
}

unsafe fn send_open_paths(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if let Some(proxy) = OPEN_PROXY.get() {
        let _ = proxy.send_event(AppEvent::OpenPaths(paths));
    }
}

unsafe extern "C-unwind" fn application_open_urls(
    _this: *mut AnyObject,
    _cmd: *mut AnyObject,
    _application: *mut AnyObject,
    urls: *mut AnyObject,
) {
    if urls.is_null() {
        return;
    }
    let count: usize = unsafe { msg_send![urls, count] };
    let mut paths = Vec::new();
    for index in 0..count {
        let url: *mut AnyObject = unsafe { msg_send![urls, objectAtIndex: index] };
        if let Some(path) = unsafe { url_to_path(url) } {
            paths.push(path);
        }
    }
    unsafe { send_open_paths(paths) };
}

unsafe extern "C-unwind" fn application_open_files(
    _this: *mut AnyObject,
    _cmd: *mut AnyObject,
    _application: *mut AnyObject,
    files: *mut AnyObject,
) {
    if files.is_null() {
        return;
    }
    let count: usize = unsafe { msg_send![files, count] };
    let mut paths = Vec::new();
    for index in 0..count {
        let file: *mut AnyObject = unsafe { msg_send![files, objectAtIndex: index] };
        if let Some(path) = unsafe { nsstring_to_string(file) } {
            paths.push(PathBuf::from(path));
        }
    }
    unsafe { send_open_paths(paths) };
}

fn imp_from<T>(func: T) -> Imp {
    unsafe { std::mem::transmute_copy(&func) }
}

/// Winit owns the NSApplication delegate, so add open-document callbacks to
/// its existing delegate class instead of replacing it.
pub(crate) fn install(proxy: EventLoopProxy<AppEvent>) {
    let _ = OPEN_PROXY.set(proxy);

    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if app.is_null() {
            return;
        }
        let delegate: *mut AnyObject = msg_send![app, delegate];
        if delegate.is_null() {
            return;
        }
        let cls: *mut AnyClass = msg_send![delegate, class];
        if cls.is_null() {
            return;
        }

        let types = c"v@:@@";
        class_addMethod(
            cls,
            Sel::register(c"application:openURLs:"),
            imp_from(application_open_urls as unsafe extern "C-unwind" fn(_, _, _, _)),
            types.as_ptr(),
        );
        class_addMethod(
            cls,
            Sel::register(c"application:openFiles:"),
            imp_from(application_open_files as unsafe extern "C-unwind" fn(_, _, _, _)),
            types.as_ptr(),
        );
    }
}
