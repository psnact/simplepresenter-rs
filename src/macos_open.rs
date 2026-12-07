//! macOS document-open events.
//!
//! Finder/LaunchServices does not pass double-clicked documents as ordinary
//! command-line arguments. It sends `application:openFiles:` (or sometimes
//! `application:openURLs:`/`application:openFile:`) to the app delegate. Winit
//! installs its own delegate, so instead of replacing that delegate we add the
//! document-open methods to its class and queue the paths until the egui app is
//! ready to consume them.

#![allow(unsafe_code)]
#![allow(non_snake_case)]

use std::mem;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{ffi, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{MainThreadMarker, NSArray, NSString, NSURL};

static OPEN_FILES: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
static REPAINT_CONTEXT: OnceLock<egui::Context> = OnceLock::new();

fn open_files_queue() -> &'static Mutex<Vec<PathBuf>> {
    OPEN_FILES.get_or_init(|| Mutex::new(Vec::new()))
}

fn enqueue(path: String) {
    if path.is_empty() {
        return;
    }
    let mut queued = false;
    if let Ok(mut files) = open_files_queue().lock() {
        let path = PathBuf::from(path);
        if !files.contains(&path) {
            files.push(path);
            queued = true;
        }
    }
    if queued && let Some(ctx) = REPAINT_CONTEXT.get() {
        // The Apple event itself is invisible to winit/egui. Wake egui up so a
        // file opened while the app is already running is loaded immediately.
        ctx.request_repaint();
    }
}

/// Lets the delegate callbacks wake the egui event loop after the app exists.
pub fn set_repaint_context(ctx: egui::Context) {
    let _ = REPAINT_CONTEXT.set(ctx);
}

/// Paths received from LaunchServices since the last call.
pub fn take_open_files() -> Vec<PathBuf> {
    open_files_queue()
        .lock()
        .map(|mut files| std::mem::take(&mut *files))
        .unwrap_or_default()
}

extern "C" fn application_openFiles(
    _this: &AnyObject,
    _sel: Sel,
    _application: &NSApplication,
    filenames: &NSArray<NSString>,
) {
    for i in 0..filenames.len() {
        if let Some(filename) = filenames.get(i) {
            enqueue(filename.to_string());
        }
    }
}

extern "C" fn application_openFile(
    _this: &AnyObject,
    _sel: Sel,
    _application: &NSApplication,
    filename: &NSString,
) -> bool {
    enqueue(filename.to_string());
    true
}

extern "C" fn application_openURLs(
    _this: &AnyObject,
    _sel: Sel,
    _application: &NSApplication,
    urls: &NSArray<NSURL>,
) {
    for i in 0..urls.len() {
        if let Some(url) = urls.get(i) {
            if let Some(path) = unsafe { url.path() } {
                enqueue(path.to_string());
            }
        }
    }
}

type OpenFilesImpl = extern "C" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSString>);
type OpenFileImpl = extern "C" fn(&AnyObject, Sel, &NSApplication, &NSString) -> bool;
type OpenUrlsImpl = extern "C" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);

unsafe fn add_method(cls: *mut ffi::objc_class, sel: Sel, imp: Imp, types: &std::ffi::CStr) {
    // If the method is already present there is nothing to do; failure to add
    // it for that reason is harmless.
    let _ = unsafe { ffi::class_addMethod(cls, sel.as_ptr(), Some(imp), types.as_ptr()) };
}

/// Adds document-open handlers to the application delegate created by winit.
/// Must be called on the main thread after winit has created its delegate and
/// before the event loop starts delivering Apple events.
pub fn install_open_file_handlers() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = (unsafe { app.delegate() }) else {
        return;
    };
    let object = Retained::as_ptr(&delegate).cast::<ffi::objc_object>();
    let cls = unsafe { ffi::object_getClass(object) }.cast_mut();

    // These methods take both the sender and the document argument; omitting
    // the sender corrupts the Objective-C call frame and crashes on open.
    let open_files = unsafe { mem::transmute::<OpenFilesImpl, Imp>(application_openFiles) };
    let open_file = unsafe { mem::transmute::<OpenFileImpl, Imp>(application_openFile) };
    let open_urls = unsafe { mem::transmute::<OpenUrlsImpl, Imp>(application_openURLs) };
    unsafe {
        add_method(cls, sel!(application:openFiles:), open_files, c"v@:@@");
        add_method(cls, sel!(application:openFile:), open_file, c"B@:@@");
        add_method(cls, sel!(application:openURLs:), open_urls, c"v@:@@");
    }
}
