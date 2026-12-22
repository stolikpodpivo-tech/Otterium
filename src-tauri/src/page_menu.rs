//! The right-click menu of web pages, drawn by Otterium (ctx view) instead
//! of the Edge one. WebView2 hands over its own items (copy, save image,
//! inspect...) with their command ids; the main window adds Otterium's
//! (search the selection, open in background, search by image, translate,
//! reader mode) and sends back what was chosen.

use std::cell::RefCell;
use std::collections::HashMap;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, ContextMenuRequestedEventHandler};
use windows_core::{Interface, BOOL, PWSTR};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: i32,
    label: String,
    hint: String,
    sep: bool,
    disabled: bool,
}

thread_local! {
    static PENDING: RefCell<HashMap<u64, (ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral, String)>> = RefCell::new(HashMap::new());
    static NEXT: RefCell<u64> = const { RefCell::new(1) };
}

unsafe fn text(f: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

unsafe fn items_of(list: &ICoreWebView2ContextMenuItemCollection, out: &mut Vec<Item>) {
    let mut n = 0u32;
    let _ = list.Count(&mut n);
    for i in 0..n {
        let Ok(it) = list.GetValueAtIndex(i) else { continue };
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
        let _ = it.Kind(&mut kind);
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            out.push(Item { id: -1, label: String::new(), hint: String::new(), sep: true, disabled: false });
            continue;
        }
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
            // Sub-menus (share, writing direction) are rare: their items go inline.
            if let Ok(children) = it.Children() {
                items_of(&children, out);
            }
            continue;
        }
        let mut id = 0i32;
        let _ = it.CommandId(&mut id);
        let mut on = BOOL(1);
        let _ = it.IsEnabled(&mut on);
        let label = text(|p| it.Label(p)).replace('&', "");
        let hint = text(|p| it.ShortcutKeyDescription(p));
        out.push(Item { id, label, hint, sep: false, disabled: !on.as_bool() });
    }
}

/// Hooks one page view (UI thread).
pub fn attach(app: &AppHandle, core: &ICoreWebView2, label: String) {
    let Ok(core11) = core.cast::<ICoreWebView2_11>() else { return };
    let app = app.clone();
    let mut token = 0i64;
    unsafe {
        let _ = core11.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let Ok(target) = args.ContextMenuTarget() else { return Ok(()) };
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let _ = args.SetHandled(true);
                let mut items = Vec::new();
                if let Ok(list) = args.MenuItems() {
                    items_of(&list, &mut items);
                }
                let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
                let _ = target.Kind(&mut kind);
                let flag = |f: &dyn Fn(*mut BOOL) -> windows_core::Result<()>| { let mut b = BOOL(0); let _ = f(&mut b); b.as_bool() };
                let link = if flag(&|b| target.HasLinkUri(b)) { text(|p| target.LinkUri(p)) } else { String::new() };
                let src = if flag(&|b| target.HasSourceUri(b)) { text(|p| target.SourceUri(p)) } else { String::new() };
                let selection = if flag(&|b| target.HasSelection(b)) { text(|p| target.SelectionText(p)) } else { String::new() };
                let editable = flag(&|b| target.IsEditable(b));
                let page = text(|p| target.PageUri(p));
                let mut pt = windows::Win32::Foundation::POINT::default();
                let _ = args.Location(&mut pt);
                // Page pixels -> CSS pixels of the main window.
                let (mut x, mut y) = (pt.x as f64, pt.y as f64);
                if let Some(view) = app.get_webview(&label) {
                    let scale = app.get_window("main").and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
                    if let Ok(pos) = view.position() {
                        x += pos.x as f64;
                        y += pos.y as f64;
                    }
                    let z = crate::browser::ui_zoom();
                    x = x / scale / z;
                    y = y / scale / z;
                }
                let req = NEXT.with(|n| { let mut n = n.borrow_mut(); let v = *n; *n += 1; v });
                PENDING.with(|p| p.borrow_mut().insert(req, (args.clone(), deferral, label.clone())));
                let kind = match kind {
                    k if k == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => "image",
                    k if k == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT => "text",
                    k if k == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => "video",
                    k if k == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => "audio",
                    _ => "page",
                };
                let _ = app.emit_to("main", "page-menu", serde_json::json!({
                    "req": req, "x": x, "y": y, "items": items, "kind": kind,
                    "link": link, "src": src, "selection": selection, "editable": editable, "page": page,
                }));
                Ok(())
            })),
            &mut token,
        );
    }
}

/// The user chose `command` (a WebView2 command id) or closed the menu (-1).
#[tauri::command]
pub fn page_menu_pick(app: AppHandle, req: u64, command: i32) {
    let handle = app.clone();
    let _ = handle.run_on_main_thread(move || {
        if let Some((args, deferral, label)) = PENDING.with(|p| p.borrow_mut().remove(&req)) {
            unsafe {
                if command >= 0 {
                    // Paste, undo and the like act where the page has focus.
                    if let Some(view) = app.get_webview(&label) {
                        let _ = view.set_focus();
                    }
                    let _ = args.SetSelectedCommandId(command);
                }
                let _ = deferral.Complete();
            }
        }
    });
}
