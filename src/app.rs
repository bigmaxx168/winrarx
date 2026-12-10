//! Main window, controls, navigation and commands.

use crate::archive::{self, ArchKind, Entry};
use crate::{dialogs, icons, prefs, ui, util};
use std::path::{Component, Path, PathBuf};
use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::{HBRUSH, HFONT, HICON, HMENU, HWND, POINT, RECT, SIZE};
use winapi::um::commctrl::*;
use winapi::um::dwmapi::DwmSetWindowAttribute;
use winapi::um::fileapi::GetLogicalDriveStringsW;
use winapi::um::uxtheme::SetWindowTheme;
use winapi::um::wingdi::{
    CreateSolidBrush, DeleteObject, GetStockObject, GetTextExtentPoint32W, Polygon, RGB,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, NULL_PEN, TRANSPARENT,
};
use winapi::um::shellapi::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use winapi::um::winuser::*;

const CMD_OPEN: u32 = 100;
const CMD_EXIT: u32 = 101;
const CMD_ADD: u32 = 110;
const CMD_EXTRACT: u32 = 111;
const CMD_EXTRACT_HERE: u32 = 112;
const CMD_TEST: u32 = 113;
const CMD_VIEW: u32 = 114;
const CMD_DELETE: u32 = 115;
const CMD_RENAME: u32 = 116;
const CMD_FIND: u32 = 117;
const CMD_INFO: u32 = 118;
const CMD_COMMENT: u32 = 119;
const CMD_REPAIR: u32 = 120;
const CMD_WIZARD: u32 = 121;
const CMD_PROTECT: u32 = 122;
const CMD_SFX: u32 = 123;
const CMD_ABOUT: u32 = 130;
const CMD_SETTINGS: u32 = 131;
const CMD_FOLDERS: u32 = 132;
const CMD_DARK: u32 = 133;
const CMD_ELZY: u32 = 134;
const CMD_REFRESH: u32 = 140;
const CMD_SELECT_ALL: u32 = 141;
const CMD_UP: u32 = 142;
const CMD_OPEN_FILE: u32 = 143;
const CMD_FAVORITES: u32 = 144;

const TIMER_TREE: usize = 7;

#[derive(Clone)]
enum View {
    Fs(PathBuf),
    Archive { path: PathBuf, kind: ArchKind, inner: String },
}

/// Colour set for the two built-in themes. Values are COLORREFs.
#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
}

impl Palette {
    fn window(&self) -> u32 {
        if self.dark { RGB(30, 30, 30) } else { RGB(240, 240, 240) }
    }
    fn panel(&self) -> u32 {
        if self.dark { RGB(45, 45, 48) } else { RGB(240, 240, 240) }
    }
    fn field(&self) -> u32 {
        if self.dark { RGB(37, 37, 38) } else { RGB(255, 255, 255) }
    }
    fn text(&self) -> u32 {
        if self.dark { RGB(232, 232, 232) } else { RGB(0, 0, 0) }
    }
    fn dim(&self) -> u32 {
        if self.dark { RGB(165, 165, 170) } else { RGB(90, 90, 90) }
    }
    fn border(&self) -> u32 {
        if self.dark { RGB(64, 64, 70) } else { RGB(160, 160, 160) }
    }
    fn hot(&self) -> u32 {
        if self.dark { RGB(62, 70, 80) } else { RGB(219, 235, 247) }
    }
    fn accent(&self) -> u32 {
        if self.dark { RGB(86, 166, 255) } else { RGB(0, 90, 200) }
    }
}

/// Brushes kept alive for the lifetime of the window; recreated on theme change.
struct Brushes {
    window: HBRUSH,
    panel: HBRUSH,
    field: HBRUSH,
    hot: HBRUSH,
    border: HBRUSH,
}

unsafe fn make_brushes(p: Palette) -> Brushes {
    Brushes {
        window: CreateSolidBrush(p.window()),
        panel: CreateSolidBrush(p.panel()),
        field: CreateSolidBrush(p.field()),
        hot: CreateSolidBrush(p.hot()),
        border: CreateSolidBrush(p.border()),
    }
}

unsafe fn drop_brushes(b: Brushes) {
    for h in [b.window, b.panel, b.field, b.hot, b.border] {
        if !h.is_null() {
            DeleteObject(h as _);
        }
    }
}

pub struct App {
    hwnd: HWND,
    font: HFONT,
    icon: HICON,
    hcursor_split: winapi::shared::windef::HCURSOR,
    toolbar: HWND,
    address: HWND,
    up_btn: HWND,
    up_icon: HICON,
    tree: HWND,
    list: HWND,
    header: HWND,
    status: HWND,
    tb_icons: HIMAGELIST,
    small_icons: HIMAGELIST,
    toolbar_h: i32,
    content_top: i32,
    tree_width: i32,
    tree_visible: bool,
    tree_idle: u32,
    split_press: bool,
    split_down_x: i32,
    status_h: i32,
    pal: Palette,
    brushes: Brushes,
    columns: Vec<(String, i32, i32)>,
    view: View,
    entries: Vec<Entry>,
    visible: Vec<usize>,
    sort_col: usize,
    sort_asc: bool,
    filter: String,
    comment: String,
    tree_paths: Vec<PathBuf>,
    syncing: bool,
    dragging_split: bool,
    hot_cmd: i32,
}

impl App {
    pub unsafe fn new(hwnd: HWND) -> App {
        let font = ui::create_font(12);
        let icon = load_app_icon();
        let tb_icons = icons::toolbar_imagelist();
        let small_icons = icons::small_imagelist();
        let hcursor_split = LoadCursorW(std::ptr::null_mut(), IDC_SIZEWE);
        let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\"));
        let dark = prefs::get("DarkMode").map(|v| v != 0).unwrap_or(false);
        let pal = Palette { dark };
        let tree_width = prefs::get("TreeWidth")
            .filter(|v| *v >= 140)
            .map(|v| v as i32)
            .unwrap_or(215);

        let mut app = App {
            hwnd,
            font,
            icon,
            hcursor_split,
            toolbar: std::ptr::null_mut(),
            address: std::ptr::null_mut(),
            up_btn: std::ptr::null_mut(),
            up_icon: std::ptr::null_mut(),
            tree: std::ptr::null_mut(),
            list: std::ptr::null_mut(),
            header: std::ptr::null_mut(),
            status: std::ptr::null_mut(),
            tb_icons,
            small_icons,
            toolbar_h: 80,
            content_top: 112,
            tree_width,
            tree_visible: true,
            tree_idle: 0,
            split_press: false,
            split_down_x: 0,
            status_h: 24,
            pal,
            brushes: make_brushes(pal),
            columns: Vec::new(),
            view: View::Fs(current),
            entries: Vec::new(),
            visible: Vec::new(),
            sort_col: 0,
            sort_asc: true,
            filter: String::new(),
            comment: String::new(),
            tree_paths: Vec::new(),
            syncing: false,
            dragging_split: false,
            hot_cmd: 0,
        };

        app.create_menu();
        app.create_toolbar();
        app.create_address_bar();
        app.create_tree();
        app.create_list();
        app.create_status();
        app.apply_theme();
        app.populate_drives();
        DragAcceptFiles(hwnd, 1);
        SetTimer(hwnd, TIMER_TREE, 500, None);

        if !app.icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, app.icon as LPARAM);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, app.icon as LPARAM);
        }

        app.refresh();
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        app.layout();
        if let View::Fs(dir) = app.view.clone() {
            app.sync_tree(&dir);
        }
        app
    }

    unsafe fn create_menu(&mut self) {
        let menu = CreateMenu();
        let file = CreatePopupMenu();
        AppendMenuW(file, MF_STRING, CMD_OPEN as usize, util::wide("&Open archive...\tCtrl+O").as_ptr());
        AppendMenuW(file, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(file, MF_STRING, CMD_FAVORITES as usize, util::wide("&Favorites").as_ptr());
        AppendMenuW(file, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(file, MF_STRING, CMD_EXIT as usize, util::wide("E&xit").as_ptr());
        AppendMenuW(menu, MF_POPUP, file as usize, util::wide("&File").as_ptr());

        let cmd = CreatePopupMenu();
        AppendMenuW(cmd, MF_STRING, CMD_ADD as usize, util::wide("&Add files to archive...").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_EXTRACT as usize, util::wide("E&xtract to specified folder...").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_EXTRACT_HERE as usize, util::wide("Extract &here").as_ptr());
        AppendMenuW(cmd, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(cmd, MF_STRING, CMD_TEST as usize, util::wide("&Test archived files").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_VIEW as usize, util::wide("&View file").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_DELETE as usize, util::wide("De&lete files").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_RENAME as usize, util::wide("&Rename file").as_ptr());
        AppendMenuW(cmd, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(cmd, MF_STRING, CMD_FIND as usize, util::wide("&Find files").as_ptr());
        AppendMenuW(cmd, MF_STRING, CMD_INFO as usize, util::wide("Show &information").as_ptr());
        AppendMenuW(cmd, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(cmd, MF_STRING, CMD_REPAIR as usize, util::wide("&Repair archive").as_ptr());
        AppendMenuW(menu, MF_POPUP, cmd as usize, util::wide("&Commands").as_ptr());

        let tools = CreatePopupMenu();
        AppendMenuW(tools, MF_STRING, CMD_WIZARD as usize, util::wide("&Wizard...").as_ptr());
        AppendMenuW(tools, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(tools, MF_STRING, CMD_COMMENT as usize, util::wide("Show &comment").as_ptr());
        AppendMenuW(tools, MF_STRING, CMD_PROTECT as usize, util::wide("&Protect archive").as_ptr());
        AppendMenuW(tools, MF_STRING, CMD_SFX as usize, util::wide("&Generate SFX archive").as_ptr());
        AppendMenuW(menu, MF_POPUP, tools as usize, util::wide("&Tools").as_ptr());

        let fav = CreatePopupMenu();
        AppendMenuW(fav, MF_STRING, CMD_FAVORITES as usize, util::wide("&Organize favorites...").as_ptr());
        AppendMenuW(menu, MF_POPUP, fav as usize, util::wide("F&avorites").as_ptr());

        let opts = CreatePopupMenu();
        // The folder pane starts visible; its auto-hide state is not persisted.
        AppendMenuW(opts, MF_STRING | MF_CHECKED, CMD_FOLDERS as usize, util::wide("Show &folders pane").as_ptr());
        let dark_flags = MF_STRING | if self.pal.dark { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(opts, dark_flags, CMD_DARK as usize, util::wide("&Dark mode").as_ptr());
        AppendMenuW(opts, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(opts, MF_STRING, CMD_SETTINGS as usize, util::wide("&Settings...").as_ptr());
        AppendMenuW(menu, MF_POPUP, opts as usize, util::wide("&Options").as_ptr());

        let help = CreatePopupMenu();
        AppendMenuW(help, MF_STRING, CMD_ELZY as usize, util::wide("Built by &elzylabs.com").as_ptr());
        AppendMenuW(help, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(help, MF_STRING, CMD_ABOUT as usize, util::wide("&About WinrarX...").as_ptr());
        AppendMenuW(menu, MF_POPUP, help as usize, util::wide("&Help").as_ptr());

        SetMenu(self.hwnd, menu);
    }

    unsafe fn create_toolbar(&mut self) {
        let style = WS_CHILD | WS_VISIBLE | TBSTYLE_FLAT | TBSTYLE_TOOLTIPS | CCS_NODIVIDER | CCS_NORESIZE;
        let tb = CreateWindowExW(
            0,
            util::wide("ToolbarWindow32").leak().as_ptr(),
            std::ptr::null(),
            style,
            0,
            0,
            0,
            0,
            self.hwnd,
            1 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.toolbar = tb;
        let old = SetWindowLongPtrW(tb, GWLP_WNDPROC, toolbar_proc as isize);
        TOOLBAR_OLD_PROC = std::mem::transmute(old);
        SendMessageW(tb, TB_BUTTONSTRUCTSIZE, std::mem::size_of::<TBBUTTON>(), 0);
        SendMessageW(tb, TB_SETIMAGELIST, 0, self.tb_icons as LPARAM);

        // WinRAR draws the icon with the button caption underneath, so the
        // captions live in the toolbar's string pool.
        let labels = "Add\0Extract To\0Test\0View\0Delete\0Find\0Wizard\0Info\0Repair\0Folders\0\0";
        let mut label_buf: Vec<u16> = labels.encode_utf16().collect();
        label_buf.push(0);
        SendMessageW(tb, TB_ADDSTRINGW, 0, label_buf.as_ptr() as LPARAM);
        SendMessageW(tb, TB_SETBUTTONSIZE, 0, (76 | (70 << 16)) as LPARAM);

        let defs: &[(i32, bool)] = &[
            (CMD_ADD as i32, false),
            (CMD_EXTRACT as i32, false),
            (CMD_TEST as i32, false),
            (CMD_VIEW as i32, false),
            (CMD_DELETE as i32, false),
            (CMD_FIND as i32, false),
            (CMD_WIZARD as i32, false),
            (CMD_INFO as i32, false),
            (-1, true),
            (CMD_REPAIR as i32, false),
            (-1, true),
            (CMD_FOLDERS as i32, false),
        ];
        let mut buttons: Vec<TBBUTTON> = Vec::new();
        let mut img = 0i32;
        for (id, sep) in defs {
            let mut b: TBBUTTON = std::mem::zeroed();
            if *sep {
                b.fsStyle = BTNS_SEP as u8;
                b.iBitmap = 8;
            } else {
                b.iBitmap = img;
                b.idCommand = *id;
                b.fsState = TBSTATE_ENABLED as u8;
                b.fsStyle = BTNS_BUTTON as u8;
                b.iString = img as isize;
                img += 1;
            }
            buttons.push(b);
        }
        SendMessageW(
            tb,
            TB_ADDBUTTONSW,
            buttons.len() as WPARAM,
            buttons.as_mut_ptr() as LPARAM,
        );
        SendMessageW(tb, TB_AUTOSIZE, 0, 0);
        let sz = SendMessageW(tb, TB_GETBUTTONSIZE, 0, 0) as u32;
        let button_h = (sz >> 16) as i32;
        self.toolbar_h = (button_h + 8).max(36);

    }

    unsafe fn create_address_bar(&mut self) {
        let top = self.toolbar_h;
        let up = CreateWindowExW(
            0,
            util::wide("BUTTON").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            6,
            top + 4,
            28,
            24,
            self.hwnd,
            900 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.up_btn = up;
        self.up_icon = icons::up_icon();
        ui::set_font(up, self.font);
        let edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            util::wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            40,
            top + 4,
            400,
            24,
            self.hwnd,
            901 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.address = edit;
        ui::set_font(edit, self.font);
    }

    unsafe fn create_tree(&mut self) {
        let style = WS_CHILD | WS_VISIBLE | TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS;
        let tree = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            util::wide("SysTreeView32").as_ptr(),
            std::ptr::null(),
            style,
            0,
            0,
            200,
            300,
            self.hwnd,
            902 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.tree = tree;
        ui::set_font(tree, self.font);
        SendMessageW(tree, TVM_SETIMAGELIST, TVSIL_NORMAL as WPARAM, self.small_icons as LPARAM);
        SendMessageW(tree, TVM_SETITEMHEIGHT, 18, 0);
    }

    unsafe fn create_list(&mut self) {
        let style = WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER;
        let list = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            util::wide("SysListView32").as_ptr(),
            std::ptr::null(),
            style,
            200,
            0,
            600,
            300,
            self.hwnd,
            903 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.list = list;
        ui::set_font(list, self.font);
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as WPARAM,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as LPARAM,
        );
        SendMessageW(list, LVM_SETIMAGELIST, LVSIL_SMALL as WPARAM, self.small_icons as LPARAM);
        self.create_columns(false);
        self.header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    }

    unsafe fn create_status(&mut self) {
        let st = CreateWindowExW(
            0,
            util::wide("msctls_statusbar32").leak().as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | SBARS_SIZEGRIP,
            0,
            0,
            100,
            24,
            self.hwnd,
            904 as HMENU,
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        self.status = st;
        ui::set_font(st, self.font);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut rc);
        let parts = [rc.right - 300, rc.right - 170, -1];
        SendMessageW(st, SB_SETPARTS, 3, parts.as_ptr() as LPARAM);
        self.set_status_link();
    }

    unsafe fn set_status_link(&self) {
        let mut text = util::wide("elzylabs.com");
        SendMessageW(self.status, SB_SETTEXTW, 2, text.as_mut_ptr() as LPARAM);
    }

    unsafe fn create_columns(&mut self, archive: bool) {
        let list = self.list;
        let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        let count = SendMessageW(header, HDM_GETITEMCOUNT, 0, 0);
        for _ in 0..count {
            SendMessageW(list, LVM_DELETECOLUMN, 0, 0);
        }
        let defs: Vec<(&str, i32, i32)> = if archive {
            vec![
                ("Name", 300, LVCFMT_LEFT),
                ("Size", 90, LVCFMT_RIGHT),
                ("Packed", 90, LVCFMT_RIGHT),
                ("Ratio", 60, LVCFMT_RIGHT),
                ("Modified", 135, LVCFMT_LEFT),
                ("CRC32", 85, LVCFMT_LEFT),
                ("Method", 80, LVCFMT_LEFT),
            ]
        } else {
            vec![
                ("Name", 340, LVCFMT_LEFT),
                ("Size", 100, LVCFMT_RIGHT),
                ("Type", 150, LVCFMT_LEFT),
                ("Modified", 145, LVCFMT_LEFT),
            ]
        };
        self.columns = defs.iter().map(|(n, w, f)| (n.to_string(), *w, *f)).collect();
        for (i, (name, width, fmt)) in defs.iter().enumerate() {
            let mut text = util::wide(name);
            let mut col: LVCOLUMNW = std::mem::zeroed();
            col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT | LVCF_SUBITEM;
            col.fmt = *fmt;
            col.cx = *width;
            col.pszText = text.as_mut_ptr();
            col.iSubItem = i as i32;
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &mut col as *mut LVCOLUMNW as LPARAM);
        }
        if !header.is_null() {
            SendMessageW(header, WM_SETFONT, self.font as WPARAM, 1);
        }
    }

    unsafe fn populate_drives(&mut self) {
        SendMessageW(self.tree, TVM_DELETEITEM, 0, TVI_ROOT as LPARAM);
        self.tree_paths.clear();
        let mut buf = [0u16; 1024];
        let len = GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr());
        let mut start = 0usize;
        for i in 0..len as usize {
            if buf[i] == 0 {
                if i > start {
                    let drive = String::from_utf16_lossy(&buf[start..i]);
                    if !drive.is_empty() {
                        self.add_tree_item(TVI_ROOT, &drive, PathBuf::from(&drive), 3, true);
                    }
                }
                start = i + 1;
            }
        }
    }

    unsafe fn add_tree_item(
        &mut self,
        parent: winapi::um::commctrl::HTREEITEM,
        text: &str,
        path: PathBuf,
        image: i32,
        expandable: bool,
    ) -> winapi::um::commctrl::HTREEITEM {
        let idx = self.tree_paths.len();
        self.tree_paths.push(path);
        let mut text_w = util::wide(text);
        let mut tvi: TVITEMW = std::mem::zeroed();
        tvi.mask = TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_SELECTEDIMAGE | TVIF_CHILDREN;
        tvi.pszText = text_w.as_mut_ptr();
        tvi.iImage = image;
        tvi.iSelectedImage = image;
        tvi.lParam = idx as LPARAM;
        tvi.cChildren = if expandable { 1 } else { 0 };
        let mut ins: TVINSERTSTRUCTW = std::mem::zeroed();
        ins.hParent = parent;
        ins.hInsertAfter = TVI_LAST;
        *ins.u.item_mut() = tvi;
        let item = SendMessageW(self.tree, TVM_INSERTITEMW, 0, &mut ins as *mut TVINSERTSTRUCTW as LPARAM)
            as winapi::um::commctrl::HTREEITEM;
        if expandable {
            self.add_dummy_child(item);
        }
        item
    }

    unsafe fn add_dummy_child(&mut self, parent: winapi::um::commctrl::HTREEITEM) {
        let mut text_w = util::wide("");
        let mut tvi: TVITEMW = std::mem::zeroed();
        tvi.mask = TVIF_TEXT | TVIF_PARAM;
        tvi.pszText = text_w.as_mut_ptr();
        tvi.lParam = -1;
        let mut ins: TVINSERTSTRUCTW = std::mem::zeroed();
        ins.hParent = parent;
        ins.hInsertAfter = TVI_LAST;
        *ins.u.item_mut() = tvi;
        SendMessageW(self.tree, TVM_INSERTITEMW, 0, &mut ins as *mut TVINSERTSTRUCTW as LPARAM);
    }

    unsafe fn ensure_tree_children(&mut self, item: winapi::um::commctrl::HTREEITEM) {
        if item.is_null() {
            return;
        }
        let first = SendMessageW(self.tree, TVM_GETNEXTITEM, TVGN_CHILD, item as LPARAM)
            as winapi::um::commctrl::HTREEITEM;
        if first.is_null() {
            return;
        }
        if tree_lparam(self.tree, first) != -1 {
            return;
        }
        SendMessageW(self.tree, TVM_DELETEITEM, 0, first as LPARAM);
        let idx = tree_lparam(self.tree, item);
        if idx < 0 {
            return;
        }
        let path = match self.tree_paths.get(idx as usize) {
            Some(p) => p.clone(),
            None => return,
        };
        let mut dirs: Vec<(String, PathBuf)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&path) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push((e.file_name().to_string_lossy().to_string(), p));
                }
            }
        }
        dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        for (name, p) in dirs {
            let has_children = has_subdirs(&p);
            self.add_tree_item(item, &name, p, 0, has_children);
        }
    }

    unsafe fn sync_tree(&mut self, dir: &Path) {
        if self.tree_paths.is_empty() {
            return;
        }
        self.syncing = true;
        let target = dir.to_string_lossy().to_lowercase();
        let mut root = SendMessageW(self.tree, TVM_GETNEXTITEM, TVGN_ROOT, 0) as winapi::um::commctrl::HTREEITEM;
        let mut best: Option<winapi::um::commctrl::HTREEITEM> = None;
        while !root.is_null() {
            let idx = tree_lparam(self.tree, root);
            if idx >= 0 {
                if let Some(p) = self.tree_paths.get(idx as usize) {
                    let ps = p.to_string_lossy().to_lowercase();
                    if target.starts_with(&ps) {
                        best = Some(root);
                    }
                }
            }
            root = SendMessageW(self.tree, TVM_GETNEXTITEM, TVGN_NEXT, root as LPARAM)
                as winapi::um::commctrl::HTREEITEM;
        }
        if let Some(mut item) = best {
            SendMessageW(self.tree, TVM_SELECTITEM, TVGN_CARET, item as LPARAM);
            SendMessageW(self.tree, TVM_EXPAND, TVE_EXPAND, item as LPARAM);
            self.ensure_tree_children(item);
            let base_idx = tree_lparam(self.tree, item);
            if base_idx >= 0 {
                if let Some(base) = self.tree_paths.get(base_idx as usize).cloned() {
                    if let Ok(rest) = dir.strip_prefix(&base) {
                        for comp in rest.components() {
                            if let Component::Normal(name) = comp {
                                let name = name.to_string_lossy().to_string();
                                let mut child = SendMessageW(self.tree, TVM_GETNEXTITEM, TVGN_CHILD, item as LPARAM)
                                    as winapi::um::commctrl::HTREEITEM;
                                let mut found = None;
                                while !child.is_null() {
                                    if tree_lparam(self.tree, child) >= 0
                                        && tree_text(self.tree, child).eq_ignore_ascii_case(&name)
                                    {
                                        found = Some(child);
                                        break;
                                    }
                                    child = SendMessageW(self.tree, TVM_GETNEXTITEM, TVGN_NEXT, child as LPARAM)
                                        as winapi::um::commctrl::HTREEITEM;
                                }
                                match found {
                                    Some(c) => {
                                        SendMessageW(self.tree, TVM_SELECTITEM, TVGN_CARET, c as LPARAM);
                                        SendMessageW(self.tree, TVM_EXPAND, TVE_EXPAND, c as LPARAM);
                                        self.ensure_tree_children(c);
                                        item = c;
                                    }
                                    None => break,
                                }
                            }
                        }
                    }
                }
            }
        }
        self.syncing = false;
    }

    fn is_archive_view(&self) -> bool {
        matches!(self.view, View::Archive { .. })
    }

    pub unsafe fn layout(&mut self) {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut rc);
        let w = rc.right;
        let h = rc.bottom;
        MoveWindow(self.toolbar, 0, 0, w, self.toolbar_h, 1);
        let top = self.toolbar_h + 2;
        MoveWindow(self.up_btn, 6, top + 3, 28, 24, 1);
        MoveWindow(self.address, 40, top + 3, (w - 46).max(100), 24, 1);
        self.content_top = top + 32;
        SendMessageW(self.status, WM_SIZE, 0, 0);
        let parts = [(w - 300).max(200), (w - 170).max(260), -1];
        SendMessageW(self.status, SB_SETPARTS, 3, parts.as_ptr() as LPARAM);
        self.set_status_link();
        let mut sr: RECT = std::mem::zeroed();
        GetWindowRect(self.status, &mut sr);
        self.status_h = (sr.bottom - sr.top).max(22);
        let content_h = (h - self.content_top - self.status_h).max(50);
        let max_tree = (w - 320).max(150);
        if self.tree_width > max_tree {
            self.tree_width = max_tree;
        }
        if self.tree_visible {
            MoveWindow(self.tree, 0, self.content_top, self.tree_width, content_h, 1);
            ShowWindow(self.tree, SW_SHOW);
        } else {
            ShowWindow(self.tree, SW_HIDE);
        }
        let list_x = if self.tree_visible { self.tree_width + 8 } else { 8 };
        MoveWindow(
            self.list,
            list_x,
            self.content_top,
            (w - list_x).max(200),
            content_h,
            1,
        );
        InvalidateRect(self.hwnd, std::ptr::null(), 0);
    }

    /// Shows or hides the folder pane. Hiding gives the list the full width.
    unsafe fn set_tree_visible(&mut self, visible: bool) {
        if self.tree_visible == visible {
            return;
        }
        self.tree_visible = visible;
        self.tree_idle = 0;
        if !visible && GetFocus() == self.tree {
            SetFocus(self.list);
        }
        let menu = GetMenu(self.hwnd);
        if !menu.is_null() {
            CheckMenuItem(
                menu,
                CMD_FOLDERS,
                MF_BYCOMMAND | if visible { MF_CHECKED } else { MF_UNCHECKED },
            );
        }
        self.layout();
    }

    /// Timer tick: auto-hides the pane once the mouse has left it, and brings
    /// it back when the cursor touches the left edge strip.
    unsafe fn tree_tick(&mut self) {
        if GetForegroundWindow() != self.hwnd {
            return;
        }
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        ScreenToClient(self.hwnd, &mut pt);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut rc);
        let in_content = pt.y >= self.content_top && pt.y < rc.bottom - self.status_h;
        if self.tree_visible {
            let inside = pt.x >= 0 && pt.x < self.tree_width + 8;
            let focused = GetFocus() == self.tree;
            if !inside && in_content && !focused && !self.dragging_split && !self.split_press {
                self.tree_idle += 1;
                if self.tree_idle >= 3 {
                    self.set_tree_visible(false);
                }
            } else {
                self.tree_idle = 0;
            }
        } else if in_content && pt.x >= 0 && pt.x < 8 {
            self.set_tree_visible(true);
        }
    }

    /// Applies the current palette to every control we own and to the title bar.
    unsafe fn apply_theme(&mut self) {
        let pal = self.pal;
        let old = std::mem::replace(&mut self.brushes, make_brushes(pal));
        drop_brushes(old);

        // The light theme paints its own backgrounds over ours, so dark mode
        // switches tree and list to the dark shell theme; the null call
        // restores the default look. Colours are set after the theme because
        // switching it resets the control's palette.
        let dark_theme = util::wide("DarkMode_Explorer");
        if pal.dark {
            SetWindowTheme(self.tree, dark_theme.as_ptr(), std::ptr::null());
            SetWindowTheme(self.list, dark_theme.as_ptr(), std::ptr::null());
        } else {
            SetWindowTheme(self.tree, std::ptr::null(), std::ptr::null());
            SetWindowTheme(self.list, std::ptr::null(), std::ptr::null());
        }

        SendMessageW(self.tree, TVM_SETBKCOLOR, 0, pal.field() as LPARAM);
        SendMessageW(self.tree, TVM_SETTEXTCOLOR, 0, pal.text() as LPARAM);
        SendMessageW(self.list, LVM_SETBKCOLOR, 0, pal.field() as LPARAM);
        SendMessageW(self.list, LVM_SETTEXTBKCOLOR, 0, pal.field() as LPARAM);
        SendMessageW(self.list, LVM_SETTEXTCOLOR, 0, pal.text() as LPARAM);

        let flag: i32 = if pal.dark { 1 } else { 0 };
        DwmSetWindowAttribute(self.hwnd, 20, &flag as *const i32 as *const _, 4);
        let caption: u32 = if pal.dark { 0x001E1E1E } else { 0xFFFFFFFF };
        DwmSetWindowAttribute(self.hwnd, 35, &caption as *const u32 as *const _, 4);

        let menu = GetMenu(self.hwnd);
        if !menu.is_null() {
            CheckMenuItem(
                menu,
                CMD_DARK,
                MF_BYCOMMAND | if pal.dark { MF_CHECKED } else { MF_UNCHECKED },
            );
        }

        for h in [self.hwnd, self.toolbar, self.tree, self.list, self.header, self.status, self.up_btn, self.address] {
            InvalidateRect(h, std::ptr::null(), 0);
        }
    }

    /// Paints the window background and the folder-pane handle strip that sits
    /// between the tree and the list.
    unsafe fn paint_frame(&self) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(self.hwnd, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut rc);
        FillRect(hdc, &rc, self.brushes.window);

        let top = self.content_top;
        let bottom = (rc.bottom - self.status_h).max(top);
        let (hx, hw) = if self.tree_visible { (self.tree_width, 8) } else { (0, 8) };
        let strip = RECT { left: hx, top, right: hx + hw, bottom };
        FillRect(hdc, &strip, self.brushes.panel);
        let left_line = RECT { left: hx, top, right: hx + 1, bottom };
        FillRect(hdc, &left_line, self.brushes.border);
        let right_line = RECT { left: hx + hw - 1, top, right: hx + hw, bottom };
        FillRect(hdc, &right_line, self.brushes.border);

        let cx = hx + hw / 2;
        let cy = (top + bottom) / 2;
        let dir = if self.tree_visible { -1 } else { 1 };
        let mut pts = [
            POINT { x: cx - 2 * dir, y: cy - 5 },
            POINT { x: cx + 2 * dir, y: cy },
            POINT { x: cx - 2 * dir, y: cy + 5 },
        ];
        let brush = CreateSolidBrush(self.pal.dim());
        let old_brush = SelectObject(hdc, brush as _);
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN as i32));
        Polygon(hdc, pts.as_mut_ptr(), 3);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(brush as _);
        EndPaint(self.hwnd, &mut ps);
    }

    /// Custom header paint, used only in dark mode: the header control has no
    /// background colour messages.
    unsafe fn paint_header(&self) {
        let hdr = self.header;
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hdr, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hdr, &mut rc);
        FillRect(hdc, &rc, self.brushes.panel);
        SelectObject(hdc, self.font as _);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, self.pal.text());
        let count = SendMessageW(hdr, HDM_GETITEMCOUNT, 0, 0) as i32;
        for i in 0..count {
            let mut buf = [0u16; 128];
            let mut item: HDITEMW = std::mem::zeroed();
            item.mask = HDI_TEXT | HDI_WIDTH | HDI_FORMAT;
            item.pszText = buf.as_mut_ptr();
            item.cchTextMax = buf.len() as i32;
            if SendMessageW(hdr, HDM_GETITEMW, i as WPARAM, &mut item as *mut HDITEMW as LPARAM) == 0 {
                continue;
            }
            let mut r: RECT = std::mem::zeroed();
            if SendMessageW(hdr, HDM_GETITEMRECT, i as WPARAM, &mut r as *mut RECT as LPARAM) == 0 {
                continue;
            }
            let fmt = if item.fmt & HDF_RIGHT != 0 {
                DT_RIGHT
            } else if item.fmt & HDF_CENTER != 0 {
                DT_CENTER
            } else {
                DT_LEFT
            };
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let mut tr = RECT { left: r.left + 7, top: r.top, right: r.right - 7, bottom: r.bottom };
            DrawTextW(
                hdc,
                buf.as_mut_ptr(),
                len as i32,
                &mut tr,
                fmt | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            if i > 0 {
                let div = RECT { left: r.left, top: 4, right: r.left + 1, bottom: rc.bottom - 4 };
                FillRect(hdc, &div, self.brushes.border);
            }
        }
        EndPaint(hdr, &mut ps);
    }

    /// Status bar: drawn here in both themes so the elzylabs.com link can be
    /// coloured and clicked.
    unsafe fn paint_status(&self) {
        let st = self.status;
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(st, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(st, &mut rc);
        FillRect(hdc, &rc, self.brushes.panel);
        let top_line = RECT { left: 0, top: 0, right: rc.right, bottom: 1 };
        FillRect(hdc, &top_line, self.brushes.border);
        SelectObject(hdc, self.font as _);
        SetBkMode(hdc, TRANSPARENT as i32);

        let parts = SendMessageW(st, SB_GETPARTS, 0, 0) as i32;
        for i in 0..parts {
            let mut r: RECT = std::mem::zeroed();
            if SendMessageW(st, SB_GETRECT, i as WPARAM, &mut r as *mut RECT as LPARAM) == 0 {
                continue;
            }
            let len = (SendMessageW(st, SB_GETTEXTLENGTHW, i as WPARAM, 0) & 0xffff) as usize;
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len + 2];
            SendMessageW(st, SB_GETTEXTW, i as WPARAM, buf.as_mut_ptr() as LPARAM);
            let link = i == 2;
            let color = if link {
                self.pal.accent()
            } else if i == 0 {
                self.pal.text()
            } else {
                self.pal.dim()
            };
            SetTextColor(hdc, color);
            let mut tr = RECT { left: r.left + 8, top: r.top + 1, right: r.right - 8, bottom: r.bottom };
            let flags = if i == 0 { DT_LEFT } else { DT_RIGHT };
            DrawTextW(
                hdc,
                buf.as_mut_ptr(),
                len as i32,
                &mut tr,
                flags | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            if link {
                let mut sz: SIZE = std::mem::zeroed();
                GetTextExtentPoint32W(hdc, buf.as_ptr(), len as i32, &mut sz);
                let right = r.right - 8;
                let left = (right - sz.cx).max(r.left);
                let underline = RECT {
                    left,
                    top: (r.top + (r.bottom - r.top) / 2 + sz.cy / 2).min(r.bottom - 2),
                    right,
                    bottom: (r.top + (r.bottom - r.top) / 2 + sz.cy / 2).min(r.bottom - 2) + 1,
                };
                let brush = CreateSolidBrush(color);
                FillRect(hdc, &underline, brush);
                DeleteObject(brush as _);
            }
        }

        // Size grip.
        let brush = CreateSolidBrush(self.pal.dim());
        let gx = rc.right - 3;
        let gy = rc.bottom - 2;
        for (dx, dy) in [(0, 0), (-4, 0), (0, -4), (-8, 0), (-4, -4), (0, -8)] {
            let dot = RECT { left: gx + dx, top: gy + dy, right: gx + dx + 1, bottom: gy + dy + 1 };
            FillRect(hdc, &dot, brush);
        }
        DeleteObject(brush as _);
        EndPaint(st, &mut ps);
    }

    /// Owner-drawn "up one level" button next to the address bar.
    unsafe fn draw_owner_button(&self, lp: LPARAM) {
        let di = &*(lp as *const DRAWITEMSTRUCT);
        if di.CtlID != 900 {
            return;
        }
        FillRect(di.hDC, &di.rcItem, self.brushes.window);
        if di.itemState & ODS_SELECTED != 0 {
            let r = RECT { left: di.rcItem.left + 1, top: di.rcItem.top + 1, right: di.rcItem.right - 1, bottom: di.rcItem.bottom - 1 };
            FillRect(di.hDC, &r, self.brushes.hot);
        }
        if !self.up_icon.is_null() {
            let w = 16;
            let h = 16;
            let x = (di.rcItem.left + di.rcItem.right - w) / 2;
            let y = (di.rcItem.top + di.rcItem.bottom - h) / 2;
            DrawIconEx(di.hDC, x, y, self.up_icon, 0, 0, 0, std::ptr::null_mut(), 3);
        }
    }


    fn archive_parts(&self) -> Option<(PathBuf, ArchKind, String)> {
        match &self.view {
            View::Archive { path, kind, inner } => Some((path.clone(), *kind, inner.clone())),
            _ => None,
        }
    }

    pub unsafe fn refresh(&mut self) {
        match self.view.clone() {
            View::Fs(dir) => {
                match list_fs(&dir) {
                    Ok(entries) => self.entries = entries,
                    Err(e) => {
                        self.entries.clear();
                        util::error(self.hwnd, &e);
                    }
                }
                self.comment.clear();
                self.create_columns(false);
            }
            View::Archive { path, kind, inner } => {
                match archive::list(kind, &path) {
                    Ok(listing) => {
                        self.entries = project_entries(&listing.entries, &inner);
                        self.comment = listing.comment;
                    }
                    Err(e) => {
                        self.entries.clear();
                        util::error(self.hwnd, &e);
                    }
                }
                self.create_columns(true);
            }
        }
        self.sort_entries();
        self.populate_list();
        self.update_address();
        self.update_status();
    }

    fn sort_entries(&mut self) {
        let col = self.sort_col;
        let asc = self.sort_asc;
        let archive = self.is_archive_view();
        self.entries.sort_by(|a, b| {
            if a.is_dir != b.is_dir {
                return if a.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
            }
            let ord = match col {
                0 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                1 => a.size.cmp(&b.size),
                2 => {
                    if archive {
                        a.packed.cmp(&b.packed)
                    } else {
                        a.method.cmp(&b.method)
                    }
                }
                3 => a.modified.cmp(&b.modified),
                4 => a.crc.cmp(&b.crc),
                5 => a.method.cmp(&b.method),
                6 => {
                    let ra = if a.size > 0 { a.packed * 100 / a.size } else { 0 };
                    let rb = if b.size > 0 { b.packed * 100 / b.size } else { 0 };
                    ra.cmp(&rb)
                }
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if asc {
                ord
            } else {
                ord.reverse()
            }
        });
    }

    pub unsafe fn populate_list(&mut self) {
        let list = self.list;
        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
        self.visible.clear();
        let archive = self.is_archive_view();
        let filter = self.filter.to_lowercase();
        for (i, e) in self.entries.iter().enumerate() {
            if !filter.is_empty() && !e.name.to_lowercase().contains(&filter) {
                continue;
            }
            self.visible.push(i);
            let row = self.visible.len() - 1;
            let mut name = util::wide(&e.name);
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM;
            item.iItem = row as i32;
            item.iSubItem = 0;
            item.pszText = name.as_mut_ptr();
            item.iImage = icon_for(e, archive) as i32;
            item.lParam = i as isize;
            SendMessageW(list, LVM_INSERTITEMW, 0, &mut item as *mut LVITEMW as LPARAM);
            let values = row_values(e, archive);
            for (col, val) in values.iter().enumerate().skip(1) {
                let mut text = util::wide(val);
                let mut sub: LVITEMW = std::mem::zeroed();
                sub.iSubItem = col as i32;
                sub.pszText = text.as_mut_ptr();
                SendMessageW(
                    list,
                    LVM_SETITEMTEXTW,
                    row as WPARAM,
                    &mut sub as *mut LVITEMW as LPARAM,
                );
            }
        }
        if !self.visible.is_empty() {
            SendMessageW(list, LVM_ENSUREVISIBLE, 0, 0);
        }
    }

    unsafe fn update_address(&self) {
        let text = match &self.view {
            View::Fs(dir) => dir.to_string_lossy().to_string(),
            View::Archive { path, inner, .. } => {
                if inner.is_empty() {
                    path.to_string_lossy().to_string()
                } else {
                    format!("{}\\{}", path.to_string_lossy(), inner.replace('/', "\\"))
                }
            }
        };
        ui::set_text(self.address, &text);
        let title = match &self.view {
            View::Fs(dir) => folder_name(dir),
            View::Archive { path, inner, .. } => {
                let base = folder_name(path);
                if inner.is_empty() {
                    base
                } else {
                    format!("{} - {}", base, inner.replace('/', "\\"))
                }
            }
        };
        SetWindowTextW(self.hwnd, util::wide(&title).as_ptr());
    }

    unsafe fn update_status(&self) {
        let sel = self.selected_indices();
        let archive = self.is_archive_view();
        let files = self.entries.iter().filter(|e| !e.is_dir).count() as u64;
        let dirs = self.entries.iter().filter(|e| e.is_dir).count() as u64;
        let total: u64 = self.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        let sel_size: u64 = sel.iter().map(|i| self.entries[*i].size).sum();
        let mut left = if dirs > 0 {
            format!(
                "Total {} and {} bytes in {}",
                plural(dirs, "folder"),
                util::thousands(total),
                plural(files, "file")
            )
        } else {
            format!("Total {}, {}", plural(files, "file"), util::size_full(total))
        };
        if !sel.is_empty() {
            left = format!(
                "Selected {}, {}",
                plural(sel.len() as u64, if archive { "file" } else { "object" }),
                util::size_full(sel_size)
            );
        }
        let mut right = String::new();
        if !self.filter.is_empty() {
            right = format!("Filter: {} ({} match)", self.filter, self.visible.len());
        }
        let mut lw = util::wide(&left);
        let mut rw = util::wide(&right);
        SendMessageW(self.status, SB_SETTEXTW, 0, lw.as_mut_ptr() as LPARAM);
        SendMessageW(self.status, SB_SETTEXTW, 1, rw.as_mut_ptr() as LPARAM);
    }

    fn selected_indices(&self) -> Vec<usize> {
        unsafe {
            let mut out = Vec::new();
            let mut start: isize = -1;
            loop {
                let idx = SendMessageW(
                    self.list,
                    LVM_GETNEXTITEM,
                    start as WPARAM,
                    LVNI_SELECTED as LPARAM,
                );
                if idx < 0 {
                    break;
                }
                start = idx;
                if let Some(&real) = self.visible.get(idx as usize) {
                    out.push(real);
                }
            }
            out
        }
    }

    fn selected_entries(&self) -> Vec<Entry> {
        self.selected_indices()
            .into_iter()
            .filter_map(|i| self.entries.get(i).cloned())
            .collect()
    }

    unsafe fn navigate_fs(&mut self, dir: PathBuf) {
        self.view = View::Fs(dir.clone());
        self.filter.clear();
        self.refresh();
        self.sync_tree(&dir);
    }

    unsafe fn open_archive(&mut self, path: PathBuf) {
        let Some(kind) = archive::detect(&path) else {
            util::error(self.hwnd, "This file is not a supported archive.");
            return;
        };
        match archive::list(kind, &path) {
            Ok(_) => {
                if let View::Archive { .. } = self.view {
                    // already in an archive, just switch
                }
                self.view = View::Archive { path: path.clone(), kind, inner: String::new() };
                self.filter.clear();
                self.refresh();
                if let Some(parent) = path.parent() {
                    self.sync_tree(parent);
                }
            }
            Err(e) => {
                if let Some(msg) = e.strip_prefix("__") {
                    let _ = msg;
                }
                util::error(self.hwnd, &e);
            }
        }
    }

    unsafe fn navigate_up(&mut self) {
        match self.view.clone() {
            View::Fs(dir) => {
                if let Some(parent) = dir.parent() {
                    self.navigate_fs(parent.to_path_buf());
                }
            }
            View::Archive { path, kind, inner } => {
                if inner.is_empty() {
                    if let Some(parent) = path.parent() {
                        self.navigate_fs(parent.to_path_buf());
                    }
                } else {
                    let mut parts: Vec<&str> = inner.split('/').filter(|s| !s.is_empty()).collect();
                    parts.pop();
                    self.view = View::Archive {
                        path,
                        kind,
                        inner: parts.join("/"),
                    };
                    self.refresh();
                }
            }
        }
    }

    unsafe fn navigate_address(&mut self) {
        let text = ui::get_text(self.address).trim().to_string();
        if text.is_empty() {
            return;
        }
        let p = PathBuf::from(&text);
        if p.is_dir() {
            self.navigate_fs(p);
            return;
        }
        if p.is_file() && archive::is_archive(&p) {
            self.open_archive(p);
            return;
        }
        // Archive-inner path: <archive>\<inner>
        if let Some((path, kind, _)) = self.archive_parts() {
            let ap = path.to_string_lossy().to_string();
            if text.len() > ap.len() && text[..ap.len()].eq_ignore_ascii_case(&ap) {
                let rest = text[ap.len()..].trim_start_matches('\\');
                let inner = rest.replace('\\', "/");
                self.view = View::Archive { path, kind, inner };
                self.filter.clear();
                self.refresh();
                return;
            }
        }
        util::warning(self.hwnd, &format!("Cannot open:\n{}", text));
    }

    /// Opens the path given on the command line: folders are browsed, archives
    /// are opened and plain files show their containing folder.
    pub unsafe fn open_target(&mut self, p: PathBuf) {
        if p.is_dir() {
            self.navigate_fs(p);
        } else if archive::is_archive(&p) {
            self.open_archive(p);
        } else if let Some(dir) = p.parent().map(|d| d.to_path_buf()) {
            self.navigate_fs(dir);
        }
    }

    unsafe fn enter_visible(&mut self, row: usize) {
        let Some(&real) = self.visible.get(row) else { return };
        let Some(e) = self.entries.get(real).cloned() else { return };
        self.enter_entry(e);
    }

    unsafe fn enter_entry(&mut self, e: Entry) {
        match self.view.clone() {
            View::Fs(_) => {
                let path = PathBuf::from(&e.path);
                if e.is_dir {
                    self.navigate_fs(path);
                } else if archive::is_archive(&path) {
                    self.open_archive(path);
                } else {
                    util::shell_open(self.hwnd, &path, None);
                }
            }
            View::Archive { path, kind, .. } => {
                if e.is_dir {
                    self.view = View::Archive { path, kind, inner: e.path.trim_end_matches('/').to_string() };
                    self.refresh();
                } else {
                    let dest = temp_dir_for(&path);
                    let _ = std::fs::create_dir_all(&dest);
                    self.run_extract(vec![e.path.clone()], dest, Some(e.path.clone()));
                }
            }
        }
    }

    unsafe fn run_extract(&mut self, names: Vec<String>, dest: PathBuf, open_after: Option<String>) {
        let Some((path, kind, _)) = self.archive_parts() else {
            return;
        };
        let mut pwd: Option<String> = None;
        loop {
            let path2 = path.clone();
            let dest2 = dest.clone();
            let names2 = names.clone();
            let pwd2 = pwd.clone();
            let res = dialogs::progress(self.hwnd, self.font, "Extracting", move |prog| {
                archive::extract(kind, &path2, &names2, &dest2, pwd2.as_deref(), &prog)
            });
            match res {
                Ok(()) => {
                    if let Some(name) = open_after.as_ref() {
                        if let Some(p) = util::safe_join(&dest, name) {
                            util::shell_open(self.hwnd, &p, None);
                        }
                    }
                    return;
                }
                Err(e) if e == archive::PASSWORD_REQUIRED || e == archive::WRONG_PASSWORD => {
                    let title = "Password required";
                    match dialogs::input_dialog(
                        self.hwnd,
                        self.font,
                        title,
                        "Enter the password for this archive:",
                        "",
                        true,
                    ) {
                        Some(p) => pwd = Some(p),
                        None => return,
                    }
                }
                Err(e) => {
                    if e != archive::CANCELLED {
                        util::error(self.hwnd, &e);
                    }
                    return;
                }
            }
        }
    }

    unsafe fn extract_to(&mut self) {
        if !self.is_archive_view() {
            util::warning(self.hwnd, "Open an archive before extracting files.");
            return;
        }
        let initial = match &self.view {
            View::Archive { path, .. } => path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("C:\\")),
            View::Fs(d) => d.clone(),
        };
        let Some(dest) = dialogs::extract_dialog(self.hwnd, self.font, &initial) else { return };
        let names: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
        self.run_extract(names, dest, None);
    }

    unsafe fn extract_here(&mut self) {
        if !self.is_archive_view() {
            util::warning(self.hwnd, "Open an archive before extracting files.");
            return;
        }
        let Some((path, _, _)) = self.archive_parts() else { return };
        let dest = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("C:\\"));
        let names: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
        self.run_extract(names, dest, None);
    }

    unsafe fn test_archive(&mut self) {
        let Some((path, kind, _)) = self.archive_parts() else {
            util::warning(self.hwnd, "Open an archive before testing it.");
            return;
        };
        let mut pwd: Option<String> = None;
        loop {
            let path2 = path.clone();
            let pwd2 = pwd.clone();
            let res = dialogs::progress(self.hwnd, self.font, "Testing archive", move |prog| {
                archive::test_archive(kind, &path2, pwd2.as_deref(), &prog).map(|rep| {
                    if rep.errors.is_empty() {
                        format!("OK\n\n{} file(s) tested.\n{} processed.", rep.files, util::size_full(rep.bytes))
                    } else {
                        format!("{} file(s) tested, {} error(s).\n\n{}", rep.files, rep.errors.len(), rep.errors.join("\n"))
                    }
                })
            });
            match res {
                Ok(msg) => {
                    util::info(self.hwnd, &msg);
                    return;
                }
                Err(e) if e == archive::PASSWORD_REQUIRED || e == archive::WRONG_PASSWORD => {
                    match dialogs::input_dialog(
                        self.hwnd,
                        self.font,
                        "Password required",
                        "Enter the password for this archive:",
                        "",
                        true,
                    ) {
                        Some(p) => pwd = Some(p),
                        None => return,
                    }
                }
                Err(e) => {
                    if e != archive::CANCELLED {
                        util::error(self.hwnd, &e);
                    }
                    return;
                }
            }
        }
    }

    unsafe fn delete_selected(&mut self) {
        let selected = self.selected_entries();
        if selected.is_empty() {
            return;
        }
        match self.view.clone() {
            View::Fs(_) => {
                let msg = format!("Delete {} selected object(s)?", selected.len());
                if !util::confirm(self.hwnd, &msg, "Delete") {
                    return;
                }
                let mut errors = Vec::new();
                for e in &selected {
                    let p = PathBuf::from(&e.path);
                    let r = if e.is_dir { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                    if let Err(err) = r {
                        errors.push(format!("{}: {}", p.display(), err));
                    }
                }
                if !errors.is_empty() {
                    util::error(self.hwnd, &errors.join("\n"));
                }
                self.refresh();
            }
            View::Archive { path, kind, .. } => {
                if kind != ArchKind::Zip {
                    util::warning(self.hwnd, "Deleting entries is supported for ZIP archives only.");
                    return;
                }
                let msg = format!("Delete {} selected file(s) from the archive?", selected.len());
                if !util::confirm(self.hwnd, &msg, "Delete") {
                    return;
                }
                let names: Vec<String> = selected.iter().map(|e| e.path.clone()).collect();
                let mut pwd: Option<String> = None;
                loop {
                    let path2 = path.clone();
                    let names2 = names.clone();
                    let pwd2 = pwd.clone();
                    let res = dialogs::progress(self.hwnd, self.font, "Deleting files", move |prog| {
                        archive::delete_zip_entries(&path2, &names2, pwd2.as_deref(), &prog)
                    });
                    match res {
                        Ok(()) => {
                            self.refresh();
                            return;
                        }
                        Err(e) if e == archive::PASSWORD_REQUIRED || e == archive::WRONG_PASSWORD => {
                            match dialogs::input_dialog(
                                self.hwnd,
                                self.font,
                                "Password required",
                                "Enter the password for this archive:",
                                "",
                                true,
                            ) {
                                Some(p) => pwd = Some(p),
                                None => return,
                            }
                        }
                        Err(e) => {
                            if e != archive::CANCELLED {
                                util::error(self.hwnd, &e);
                            }
                            return;
                        }
                    }
                }
            }
        }
    }

    unsafe fn add_files(&mut self) {
        if self.is_archive_view() {
            let files = util::open_files_dialog(self.hwnd, "Select files to add", None);
            if files.is_empty() {
                return;
            }
            let Some((path, kind, inner)) = self.archive_parts() else { return };
            if kind != ArchKind::Zip {
                util::warning(self.hwnd, "Adding files is supported for ZIP archives only.");
                return;
            }
            let res = dialogs::progress(self.hwnd, self.font, "Adding files to archive", move |prog| {
                archive::add_to_zip(&path, &files, &inner, 6, None, &prog)
            });
            dialogs::operation_result(self.hwnd, res.map(|_| String::new()));
            self.refresh();
            return;
        }
        let dir = match &self.view {
            View::Fs(d) => d.clone(),
            _ => return,
        };
        let mut sources: Vec<PathBuf> = self.selected_entries().into_iter().map(|e| PathBuf::from(e.path)).collect();
        if sources.is_empty() {
            sources = self.entries.iter().map(|e| PathBuf::from(&e.path)).collect();
        }
        if sources.is_empty() {
            util::warning(self.hwnd, "There is nothing to add.");
            return;
        }
        self.create_archive_from(sources, dir);
    }

    unsafe fn create_archive_from(&mut self, sources: Vec<PathBuf>, dir: PathBuf) {
        let base = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "archive".into());
        let name = format!("{}.zip", base);
        let Some(opts) = dialogs::add_dialog(self.hwnd, self.font, &dir, &name) else { return };
        let archive_path = opts.archive.clone();
        let sources2 = sources.clone();
        let level = opts.level;
        let password = opts.password.clone();
        let res = dialogs::progress(self.hwnd, self.font, "Creating archive", move |prog| {
            archive::create_zip(
                &archive::CreateOptions {
                    archive: &archive_path,
                    sources: &sources2,
                    level,
                    password: password.as_deref(),
                },
                &prog,
            )
            .map(|_| String::new())
        });
        match res {
            Ok(_) => {
                if opts.delete_after {
                    for s in &sources {
                        let _ = if s.is_dir() { std::fs::remove_dir_all(s) } else { std::fs::remove_file(s) };
                    }
                }
                if let View::Fs(d) = self.view.clone() {
                    self.refresh();
                    let _ = d;
                }
            }
            Err(e) if e == archive::CANCELLED => {}
            Err(e) => util::error(self.hwnd, &e),
        }
    }

    unsafe fn find_files(&mut self) {
        let initial = self.filter.clone();
        if let Some(text) = dialogs::input_dialog(
            self.hwnd,
            self.font,
            "Find files",
            "File name (part of the name):",
            &initial,
            false,
        ) {
            self.filter = text.trim().to_string();
            self.populate_list();
            self.update_status();
        }
    }

    unsafe fn show_info(&mut self) {
        match self.view.clone() {
            View::Fs(dir) => {
                let msg = format!(
                    "Folder: {}\nObjects: {}\nFiles: {}\nTotal size: {}",
                    dir.display(),
                    self.entries.len(),
                    self.entries.iter().filter(|e| !e.is_dir).count(),
                    util::size_full(self.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum())
                );
                util::info(self.hwnd, &msg);
            }
            View::Archive { path, kind, .. } => {
                let size = archive::archive_file_size(&path);
                let files = self.entries.iter().filter(|e| !e.is_dir).count();
                let unpacked: u64 = self.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                let packed: u64 = archive::list(kind, &path).map(|l| l.entries.iter().map(|e| e.packed).sum()).unwrap_or(0);
                let mut msg = format!(
                    "Archive: {}\nType: {} archive\nEntries: {}\nArchive size: {}\nUnpacked: {}\nPacked: {}\nCompression ratio: {}",
                    path.display(),
                    kind.label(),
                    files,
                    util::size_full(size),
                    util::size_full(unpacked),
                    util::size_full(packed),
                    util::ratio(packed, unpacked)
                );
                if !self.comment.is_empty() {
                    msg.push_str("\n\nComment:\n");
                    msg.push_str(&self.comment);
                }
                util::info(self.hwnd, &msg);
            }
        }
    }

    unsafe fn show_comment(&mut self) {
        let Some((path, kind, _)) = self.archive_parts() else {
            util::warning(self.hwnd, "Open an archive to show its comment.");
            return;
        };
        if kind != ArchKind::Zip {
            util::warning(self.hwnd, "Archive comments are supported for ZIP archives.");
            return;
        }
        let current = archive::zip_comment(&path).unwrap_or_default();
        if let Some(text) = dialogs::input_dialog(
            self.hwnd,
            self.font,
            "Archive comment",
            "Comment:",
            &current,
            false,
        ) {
            if let Err(e) = archive::set_zip_comment(&path, &text) {
                util::error(self.hwnd, &e);
            } else {
                self.comment = text;
                util::info(self.hwnd, "Archive comment saved.");
            }
        }
    }

    unsafe fn rename_selected(&mut self) {
        let selected = self.selected_entries();
        if selected.len() != 1 {
            util::warning(self.hwnd, "Select one file to rename.");
            return;
        }
        let e = &selected[0];
        if self.is_archive_view() {
            util::warning(self.hwnd, "Renaming entries inside archives is not supported.");
            return;
        }
        let Some(new_name) = dialogs::input_dialog(
            self.hwnd,
            self.font,
            "Rename",
            "New name:",
            &e.name,
            false,
        ) else {
            return;
        };
        if new_name.trim().is_empty() || new_name == e.name {
            return;
        }
        let old = PathBuf::from(&e.path);
        let Some(parent) = old.parent() else { return };
        let new_path = parent.join(new_name.trim());
        match std::fs::rename(&old, &new_path) {
            Ok(()) => self.refresh(),
            Err(err) => util::error(self.hwnd, &format!("Cannot rename: {}", err)),
        }
    }

    unsafe fn open_selected(&mut self) {
        let selected = self.selected_entries();
        if let Some(e) = selected.into_iter().next() {
            self.enter_entry(e);
        }
    }

    unsafe fn do_command(&mut self, id: u32) {
        match id {
            CMD_OPEN => {
                let initial = match &self.view {
                    View::Fs(d) => Some(d.clone()),
                    View::Archive { path, .. } => path.parent().map(|p| p.to_path_buf()),
                };
                if let Some(path) = util::open_file_dialog(self.hwnd, "Open archive", initial.as_deref()) {
                    self.open_archive(path);
                }
            }
            CMD_EXIT => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            CMD_ADD => self.add_files(),
            CMD_EXTRACT => self.extract_to(),
            CMD_EXTRACT_HERE => self.extract_here(),
            CMD_TEST => self.test_archive(),
            CMD_VIEW => self.open_selected(),
            CMD_DELETE => self.delete_selected(),
            CMD_RENAME => self.rename_selected(),
            CMD_FIND => self.find_files(),
            CMD_INFO => self.show_info(),
            CMD_COMMENT => self.show_comment(),
            CMD_ABOUT => {
                util::info(
                    self.hwnd,
                    "WinrarX 1.0\n\nA WinRAR-style archive manager written in Rust.\n\nSupported formats:\nZIP (read/write), 7Z (read), TAR/GZ (read), RAR (read, needs UnRAR.exe).\n\nBuilt by elzylabs.com\nhttps://elzylabs.com",
                );
            }
            CMD_ELZY => util::open_url("https://elzylabs.com"),
            CMD_FOLDERS => self.set_tree_visible(!self.tree_visible),
            CMD_DARK => {
                self.pal = Palette { dark: !self.pal.dark };
                prefs::set("DarkMode", self.pal.dark as u32);
                self.apply_theme();
            }
            CMD_SETTINGS => util::info(self.hwnd, "Settings are not available in this build."),
            CMD_REFRESH => self.refresh(),
            CMD_SELECT_ALL => {
                SendMessageW(self.list, WM_COMMAND, 0, 0);
                let count = self.visible.len();
                SendMessageW(self.list, LVM_SETITEMSTATE, !0usize, 0);
                // Select every item; LVM_SETITEMSTATE with -1 only works with a valid state.
                for i in 0..count {
                    let mut item: LVITEMW = std::mem::zeroed();
                    item.stateMask = LVIS_SELECTED;
                    item.state = LVIS_SELECTED;
                    SendMessageW(
                        self.list,
                        LVM_SETITEMSTATE,
                        i as WPARAM,
                        &mut item as *mut LVITEMW as LPARAM,
                    );
                }
                self.update_status();
            }
            CMD_UP => self.navigate_up(),
            CMD_OPEN_FILE => self.open_selected(),
            CMD_WIZARD => util::info(self.hwnd, "The WinrarX wizard is not available in this build."),
            CMD_REPAIR => util::info(
                self.hwnd,
                "Repair is not available. WinrarX can open intact ZIP, 7Z, TAR, GZ and RAR archives.",
            ),
            CMD_SFX => util::info(self.hwnd, "SFX creation requires the WinRAR SFX modules, which are not bundled."),
            CMD_PROTECT => util::info(
                self.hwnd,
                "Set a password in the Add dialog to create an encrypted ZIP archive.",
            ),
            CMD_FAVORITES => util::info(self.hwnd, "Favorites are not available in this build."),
            _ => {}
        }
    }

    unsafe fn show_context_menu(&mut self) {
        let menu = CreatePopupMenu();
        let archive = self.is_archive_view();
        AppendMenuW(menu, MF_STRING, CMD_EXTRACT_HERE as usize, util::wide("Extract here").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_EXTRACT as usize, util::wide("Extract to...").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_VIEW as usize, util::wide("Open / View").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        if archive {
            AppendMenuW(menu, MF_STRING, CMD_TEST as usize, util::wide("Test archive").as_ptr());
        }
        AppendMenuW(menu, MF_STRING, CMD_DELETE as usize, util::wide("Delete").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_ADD as usize, util::wide("Add files to archive...").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_OPEN as usize, util::wide("Open archive...").as_ptr());
        let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        if cmd != 0 {
            self.do_command(cmd as u32);
        }
    }

    unsafe fn on_drop(&mut self, drop: HDROP) {
        let count = DragQueryFileW(drop, 0xffff_ffff, std::ptr::null_mut(), 0);
        let mut files = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
            files.push(PathBuf::from(util::from_wide(&buf)));
        }
        DragFinish(drop);
        if files.is_empty() {
            return;
        }
        if files.len() == 1 && !self.is_archive_view() && archive::is_archive(&files[0]) {
            self.open_archive(files[0].clone());
            return;
        }
        if self.is_archive_view() {
            let Some((path, kind, inner)) = self.archive_parts() else { return };
            if kind != ArchKind::Zip {
                util::warning(self.hwnd, "Adding files is supported for ZIP archives only.");
                return;
            }
            let res = dialogs::progress(self.hwnd, self.font, "Adding files to archive", move |prog| {
                archive::add_to_zip(&path, &files, &inner, 6, None, &prog)
            });
            dialogs::operation_result(self.hwnd, res.map(|_| String::new()));
            self.refresh();
            return;
        }
        let dir = match &self.view {
            View::Fs(d) => d.clone(),
            _ => return,
        };
        self.create_archive_from(files, dir);
    }

    unsafe fn select_all(&mut self) {
        for i in 0..self.visible.len() {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = LVIS_SELECTED;
            item.state = LVIS_SELECTED;
            SendMessageW(self.list, LVM_SETITEMSTATE, i as WPARAM, &mut item as *mut LVITEMW as LPARAM);
        }
        self.update_status();
    }

    unsafe fn sort_by_column(&mut self, col: usize) {
        if col == self.sort_col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = true;
        }
        self.sort_entries();
        self.populate_list();
        self.update_status();
    }

    unsafe fn on_key(&mut self, key: u32) {
        match key {
            v if v == VK_DELETE as u32 => self.delete_selected(),
            v if v == VK_BACK as u32 => self.navigate_up(),
            v if v == VK_RETURN as u32 => self.open_selected(),
            v if v == VK_F3 as u32 => self.open_selected(),
            v if v == VK_F5 as u32 => self.refresh(),
            v if v == VK_ESCAPE as u32 => {
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.populate_list();
                    self.update_status();
                }
            }
            v if v == 'A' as u32 && GetKeyState(VK_CONTROL) < 0 => self.select_all(),
            _ => {}
        }
    }

    /// Draws the flat WinRAR-style toolbar: 32px icon on top, caption below,
    /// light blue hover box. The default toolbar paint would put the caption to
    /// the right of the icon, so every item is drawn here instead.
    unsafe fn toolbar_custom_draw(&self, lp: LPARAM) -> LRESULT {
        let nm = &mut *(lp as *mut NMTBCUSTOMDRAW);
        let cd = &mut nm.nmcd;
        match cd.dwDrawStage {
            CDDS_PREPAINT => {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(self.toolbar, &mut rc);
                FillRect(cd.hdc, &rc, self.brushes.panel);
                let mut line = rc;
                line.top = (rc.bottom - 1).max(rc.top);
                FillRect(cd.hdc, &line, self.brushes.border);
                let count = SendMessageW(self.toolbar, TB_BUTTONCOUNT, 0, 0) as i32;
                for i in 0..count {
                    let mut b: TBBUTTON = std::mem::zeroed();
                    let ok = SendMessageW(
                        self.toolbar,
                        TB_GETBUTTON,
                        i as WPARAM,
                        &mut b as *mut TBBUTTON as LPARAM,
                    );
                    if ok == 0 || (b.fsStyle as u32) & BTNS_SEP == 0 {
                        continue;
                    }
                    let mut r: RECT = std::mem::zeroed();
                    let got = SendMessageW(
                        self.toolbar,
                        TB_GETITEMRECT,
                        i as WPARAM,
                        &mut r as *mut RECT as LPARAM,
                    );
                    if got == 0 {
                        continue;
                    }
                    let x = (r.left + r.right) / 2;
                    let groove = RECT {
                        left: x,
                        top: r.top + 10,
                        right: x + 1,
                        bottom: r.bottom - 10,
                    };
                    FillRect(cd.hdc, &groove, self.brushes.border);
                }
                CDRF_NOTIFYITEMDRAW
            }
            CDDS_ITEMPREPAINT => {
                let mut cmd = cd.dwItemSpec as i32;
                if cmd < 100 {
                    // Older shells hand us the button index, newer ones the
                    // command id. Resolve indices through the control.
                    let mut b: TBBUTTON = std::mem::zeroed();
                    let ok = SendMessageW(
                        self.toolbar,
                        TB_GETBUTTON,
                        cmd as WPARAM,
                        &mut b as *mut TBBUTTON as LPARAM,
                    );
                    if ok != 0 {
                        cmd = b.idCommand;
                    }
                }
                if cmd == 0 {
                    // Separator: a one pixel groove.
                    let rc = cd.rc;
                    let x = (rc.left + rc.right) / 2;
                    let r = RECT { left: x, top: rc.top + 10, right: x + 1, bottom: rc.bottom - 10 };
                    FillRect(cd.hdc, &r, self.brushes.border);
                    return CDRF_SKIPDEFAULT;
                }
                let (img, label) = match toolbar_face(cmd as u32) {
                    Some(v) => v,
                    None => return CDRF_DODEFAULT,
                };
                let rc = cd.rc;
                if self.hot_cmd != 0 && cmd == self.hot_cmd {
                    let r = RECT {
                        left: rc.left + 1,
                        top: rc.top + 1,
                        right: rc.right - 1,
                        bottom: rc.bottom - 1,
                    };
                    FillRect(cd.hdc, &r, self.brushes.hot);
                    FrameRect(cd.hdc, &r, self.brushes.border);
                }
                let size = icons::TOOL_SIZE as i32;
                let x = (rc.left + rc.right - size) / 2;
                ImageList_Draw(self.tb_icons, img, cd.hdc, x, rc.top + 4, ILD_TRANSPARENT);
                let old = SelectObject(cd.hdc, self.font as _);
                SetBkMode(cd.hdc, TRANSPARENT as i32);
                SetTextColor(cd.hdc, self.pal.text());
                let mut tr = RECT {
                    left: rc.left,
                    top: rc.top + size + 6,
                    right: rc.right,
                    bottom: rc.bottom - 1,
                };
                let mut text: Vec<u16> = label.encode_utf16().collect();
                DrawTextW(
                    cd.hdc,
                    text.as_mut_ptr(),
                    text.len() as i32,
                    &mut tr,
                    DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                if !old.is_null() {
                    SelectObject(cd.hdc, old);
                }
                CDRF_SKIPDEFAULT
            }
            _ => CDRF_DODEFAULT,
        }
    }

    /// The toolbar is subclassed before the App is boxed, so the final address
    /// is handed to it once the window data pointer is stable.
    pub unsafe fn bind_self(&mut self, ptr: *mut App) {
        SetWindowLongPtrW(self.toolbar, GWLP_USERDATA, ptr as isize);
        if !self.header.is_null() {
            SetWindowLongPtrW(self.header, GWLP_USERDATA, ptr as isize);
            let old = SetWindowLongPtrW(self.header, GWLP_WNDPROC, header_proc as isize);
            HEADER_OLD_PROC = std::mem::transmute(old);
        }
        if !self.status.is_null() {
            SetWindowLongPtrW(self.status, GWLP_USERDATA, ptr as isize);
            let old = SetWindowLongPtrW(self.status, GWLP_WNDPROC, status_proc as isize);
            STATUS_OLD_PROC = std::mem::transmute(old);
        }
        // Headers are created lazily by the list view; bind again on refresh if
        // the handle was not available yet.
        if self.header.is_null() {
            let header = SendMessageW(self.list, LVM_GETHEADER, 0, 0) as HWND;
            if !header.is_null() {
                self.header = header;
                SetWindowLongPtrW(header, GWLP_USERDATA, ptr as isize);
                let old = SetWindowLongPtrW(header, GWLP_WNDPROC, header_proc as isize);
                HEADER_OLD_PROC = std::mem::transmute(old);
            }
        }
    }

    /// Recomputes which toolbar button is under the cursor and repaints when
    /// the hot button changes.
    pub unsafe fn toolbar_mouse_move(&mut self, pos: winapi::shared::windef::POINT) {
        let count = SendMessageW(self.toolbar, TB_BUTTONCOUNT, 0, 0) as i32;
        let mut hot = 0;
        for i in 0..count {
            let mut r: RECT = std::mem::zeroed();
            let ok = SendMessageW(
                self.toolbar,
                TB_GETITEMRECT,
                i as WPARAM,
                &mut r as *mut RECT as LPARAM,
            );
            if ok == 0
                || pos.x < r.left
                || pos.x >= r.right
                || pos.y < r.top
                || pos.y >= r.bottom
            {
                continue;
            }
            let mut b: TBBUTTON = std::mem::zeroed();
            if SendMessageW(
                self.toolbar,
                TB_GETBUTTON,
                i as WPARAM,
                &mut b as *mut TBBUTTON as LPARAM,
            ) != 0
            {
                hot = b.idCommand;
            }
            break;
        }
        self.set_toolbar_hot(hot);
        let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
        tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
        tme.dwFlags = TME_LEAVE;
        tme.hwndTrack = self.toolbar;
        TrackMouseEvent(&mut tme);
    }

    pub unsafe fn toolbar_mouse_leave(&mut self) {
        self.set_toolbar_hot(0);
    }

    unsafe fn set_toolbar_hot(&mut self, hot: i32) {
        if self.hot_cmd != hot {
            self.hot_cmd = hot;
            InvalidateRect(self.toolbar, std::ptr::null(), 0);
        }
    }

    unsafe fn handle_notify(&mut self, lp: LPARAM) {
        let hdr = &*(lp as *const NMHDR);
        if hdr.code == TTN_GETDISPINFOW {
            let tip = &mut *(lp as *mut NMTTDISPINFOW);
            let text = tooltip_for(hdr.idFrom as u32);
            if !text.is_empty() {
                let mut i = 0;
                for c in text.encode_utf16().take(79) {
                    tip.szText[i] = c;
                    i += 1;
                }
                tip.szText[i] = 0;
                tip.lpszText = tip.szText.as_mut_ptr();
            }
            return;
        }
        if hdr.code == NM_DBLCLK && hdr.hwndFrom == self.list {
            let item = &*(lp as *const NMITEMACTIVATE);
            if item.iItem >= 0 {
                self.enter_visible(item.iItem as usize);
            }
            return;
        }
        if hdr.code == LVN_COLUMNCLICK && hdr.hwndFrom == self.list {
            let item = &*(lp as *const NMLISTVIEW);
            self.sort_by_column(item.iSubItem.max(0) as usize);
            return;
        }
        if hdr.code == LVN_KEYDOWN && hdr.hwndFrom == self.list {
            let item = &*(lp as *const NMLVKEYDOWN);
            self.on_key(item.wVKey as u32);
            return;
        }
        if (hdr.code == LVN_ITEMCHANGED || hdr.code == LVN_ODSTATECHANGED) && hdr.hwndFrom == self.list {
            self.update_status();
            return;
        }
        if hdr.code == NM_RCLICK && hdr.hwndFrom == self.list {
            let item = &*(lp as *const NMITEMACTIVATE);
            if item.iItem >= 0 {
                let mut sel: LVITEMW = std::mem::zeroed();
                sel.stateMask = LVIS_SELECTED;
                sel.state = LVIS_SELECTED;
                SendMessageW(
                    self.list,
                    LVM_SETITEMSTATE,
                    item.iItem as WPARAM,
                    &mut sel as *mut LVITEMW as LPARAM,
                );
                self.update_status();
            }
            self.show_context_menu();
            return;
        }
        if hdr.code == TVN_SELCHANGEDW && hdr.hwndFrom == self.tree {
            if self.syncing {
                return;
            }
            let item = &*(lp as *const NMTREEVIEWW);
            let idx = item.itemNew.lParam;
            if idx >= 0 {
                if let Some(p) = self.tree_paths.get(idx as usize).cloned() {
                    self.navigate_fs(p);
                }
            }
            return;
        }
        if hdr.code == TVN_ITEMEXPANDINGW && hdr.hwndFrom == self.tree {
            let item = &*(lp as *const NMTREEVIEWW);
            if item.action == TVE_EXPAND as UINT {
                self.ensure_tree_children(item.itemNew.hItem);
            }
        }
    }
}

static mut TOOLBAR_OLD_PROC: WNDPROC = None;

unsafe extern "system" fn toolbar_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        match msg {
            WM_MOUSEMOVE => {
                let pos = winapi::shared::windef::POINT {
                    x: (lp & 0xffff) as i16 as i32,
                    y: ((lp >> 16) & 0xffff) as i16 as i32,
                };
                app.toolbar_mouse_move(pos);
            }
            WM_MOUSELEAVE => app.toolbar_mouse_leave(),
            _ => {}
        }
    }
    if TOOLBAR_OLD_PROC.is_some() {
        CallWindowProcW(TOOLBAR_OLD_PROC, hwnd, msg, wp, lp)
    } else {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

static mut STATUS_OLD_PROC: WNDPROC = None;
static mut HEADER_OLD_PROC: WNDPROC = None;

unsafe fn status_part_at(hwnd: HWND, x: i32, y: i32) -> i32 {
    let parts = SendMessageW(hwnd, SB_GETPARTS, 0, 0) as i32;
    for i in 0..parts {
        let mut r: RECT = std::mem::zeroed();
        if SendMessageW(hwnd, SB_GETRECT, i as WPARAM, &mut r as *mut RECT as LPARAM) != 0
            && x >= r.left
            && x < r.right
            && y >= r.top
            && y < r.bottom
        {
            return i;
        }
    }
    -1
}

/// Status bar: custom painted in both themes, and the third part is the
/// clickable elzylabs.com link.
unsafe extern "system" fn status_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        match msg {
            WM_PAINT => {
                app.paint_status();
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_SETCURSOR => {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                if status_part_at(hwnd, pt.x, pt.y) == 2 {
                    SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
                    return 1;
                }
            }
            WM_MOUSEMOVE => {
                let x = (lp & 0xffff) as i16 as i32;
                let y = ((lp >> 16) & 0xffff) as i16 as i32;
                let hand = status_part_at(hwnd, x, y) == 2;
                let cursor = if hand { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(std::ptr::null_mut(), cursor));
            }
            WM_LBUTTONUP => {
                let x = (lp & 0xffff) as i16 as i32;
                let y = ((lp >> 16) & 0xffff) as i16 as i32;
                if status_part_at(hwnd, x, y) == 2 {
                    util::open_url("https://elzylabs.com");
                    return 0;
                }
            }
            _ => {}
        }
    }
    if STATUS_OLD_PROC.is_some() {
        CallWindowProcW(STATUS_OLD_PROC, hwnd, msg, wp, lp)
    } else {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Column header: the header control has no colour messages, so dark mode
/// paints it directly.
unsafe extern "system" fn header_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        if app.pal.dark {
            if msg == WM_ERASEBKGND {
                return 1;
            }
            if msg == WM_PAINT {
                app.paint_header();
                return 0;
            }
        }
    }
    if HEADER_OLD_PROC.is_some() {
        CallWindowProcW(HEADER_OLD_PROC, hwnd, msg, wp, lp)
    } else {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn icon_for(e: &Entry, in_archive: bool) -> i32 {
    if e.is_dir {
        return 0;
    }
    if in_archive {
        return if archive::is_archive(Path::new(&e.name)) { 2 } else { 1 };
    }
    if archive::is_archive(Path::new(&e.path)) {
        2
    } else if util::ext_is(Path::new(&e.path), "exe") {
        5
    } else {
        1
    }
}

fn row_values(e: &Entry, archive: bool) -> [String; 7] {
    if archive {
        [
            e.name.clone(),
            if e.is_dir { String::new() } else { util::thousands(e.size) },
            if e.is_dir { String::new() } else { util::thousands(e.packed) },
            if e.is_dir || e.size == 0 { String::new() } else { util::ratio(e.packed, e.size) },
            e.modified.clone(),
            e.crc.clone(),
            e.method.clone(),
        ]
    } else {
        [
            e.name.clone(),
            if e.is_dir { String::new() } else { util::thousands(e.size) },
            e.method.clone(),
            e.modified.clone(),
            String::new(),
            String::new(),
            String::new(),
        ]
    }
}

/// Toolbar button face: image list index and the caption drawn under it.
fn toolbar_face(cmd: u32) -> Option<(i32, &'static str)> {
    match cmd {
        CMD_ADD => Some((0, "Add")),
        CMD_EXTRACT => Some((1, "Extract To")),
        CMD_TEST => Some((2, "Test")),
        CMD_VIEW => Some((3, "View")),
        CMD_DELETE => Some((4, "Delete")),
        CMD_FIND => Some((5, "Find")),
        CMD_WIZARD => Some((6, "Wizard")),
        CMD_INFO => Some((7, "Info")),
        CMD_REPAIR => Some((8, "Repair")),
        CMD_FOLDERS => Some((9, "Folders")),
        _ => None,
    }
}

fn tooltip_for(id: u32) -> &'static str {
    match id {
        CMD_ADD => "Add files to archive",
        CMD_EXTRACT => "Extract to specified folder",
        CMD_TEST => "Test archived files",
        CMD_VIEW => "View file",
        CMD_DELETE => "Delete files",
        CMD_FIND => "Find files",
        CMD_WIZARD => "Wizard",
        CMD_INFO => "Show information",
        CMD_REPAIR => "Repair archive",
        CMD_FOLDERS => "Show or hide the folder pane (hides automatically)",
        CMD_SFX => "Create SFX archive",
        CMD_COMMENT => "Show comment",
        CMD_PROTECT => "Protect archive",
        _ => "",
    }
}

unsafe fn tree_lparam(tree: HWND, item: winapi::um::commctrl::HTREEITEM) -> isize {
    let mut tvi: TVITEMW = std::mem::zeroed();
    tvi.mask = TVIF_PARAM;
    tvi.hItem = item;
    SendMessageW(tree, TVM_GETITEMW, 0, &mut tvi as *mut TVITEMW as LPARAM);
    tvi.lParam
}

unsafe fn tree_text(tree: HWND, item: winapi::um::commctrl::HTREEITEM) -> String {
    let mut buf = [0u16; 512];
    let mut tvi: TVITEMW = std::mem::zeroed();
    tvi.mask = TVIF_TEXT;
    tvi.hItem = item;
    tvi.pszText = buf.as_mut_ptr();
    tvi.cchTextMax = buf.len() as i32;
    SendMessageW(tree, TVM_GETITEMW, 0, &mut tvi as *mut TVITEMW as LPARAM);
    util::from_wide(&buf)
}

/// "1 file" / "2 files", WinRAR's status bar wording.
fn plural(n: u64, word: &str) -> String {
    if n == 1 {
        format!("{} {}", n, word)
    } else {
        format!("{} {}s", n, word)
    }
}

/// Loads the icon embedded into the executable by `build.rs`. Falls back to the
/// drawn icon when the resource is missing (windres unavailable at build time).
unsafe fn load_app_icon() -> HICON {
    let h = LoadImageW(
        winapi::um::libloaderapi::GetModuleHandleW(std::ptr::null()),
        1 as *const u16,
        IMAGE_ICON,
        0,
        0,
        LR_DEFAULTSIZE,
    ) as HICON;
    if h.is_null() {
        icons::app_icon()
    } else {
        h
    }
}

/// Last path component, used for the window title like WinRAR does.
fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| p.to_string_lossy().to_string())
}

fn has_subdirs(p: &Path) -> bool {
    match std::fs::read_dir(p) {
        Ok(rd) => rd.flatten().any(|e| e.path().is_dir()),
        Err(_) => false,
    }
}

fn attr_string(path: &Path) -> String {
    use winapi::um::fileapi::GetFileAttributesW;
    unsafe {
        let attr = GetFileAttributesW(util::wide(&path.to_string_lossy()).as_ptr());
        if attr == u32::MAX {
            return String::new();
        }
        let mut s = String::new();
        s.push(if attr & 0x1 != 0 { 'R' } else { '.' });
        s.push(if attr & 0x2 != 0 { 'H' } else { '.' });
        s.push(if attr & 0x4 != 0 { 'S' } else { '.' });
        s.push(if attr & 0x20 != 0 { 'A' } else { '.' });
        s.push(if attr & 0x10 != 0 { 'D' } else { '.' });
        s
    }
}

fn type_label(e: &Entry) -> String {
    if e.is_dir {
        return "File folder".to_string();
    }
    let ext = Path::new(&e.name)
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "zip" => "Compressed (zipped) Folder".to_string(),
        "rar" => "WinRAR archive".to_string(),
        "7z" => "7z File".to_string(),
        "tar" => "TAR File".to_string(),
        "gz" => "GZip File".to_string(),
        "tgz" => "Compressed (tar) Folder".to_string(),
        "txt" | "log" | "md" => "Text Document".to_string(),
        "exe" | "msi" => "Application".to_string(),
        "dll" => "Application extension".to_string(),
        "jpg" | "jpeg" => "JPEG File".to_string(),
        "png" => "PNG File".to_string(),
        "gif" => "GIF File".to_string(),
        "bmp" => "Bitmap image".to_string(),
        "webp" => "WebP Image".to_string(),
        "mp3" => "MP3 Audio".to_string(),
        "wav" => "Wave Sound".to_string(),
        "flac" => "FLAC audio file".to_string(),
        "mp4" => "MP4 Video".to_string(),
        "mkv" => "MKV Video".to_string(),
        "avi" => "AVI Video".to_string(),
        "pdf" => "PDF Document".to_string(),
        "py" => "Python File".to_string(),
        "rs" => "Rust Source File".to_string(),
        "toml" => "TOML File".to_string(),
        "lock" => "LOCK File".to_string(),
        "" => "File".to_string(),
        other => format!("{} File", other.to_uppercase()),
    }
}

fn list_fs(dir: &Path) -> Result<Vec<Entry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("Cannot open folder:\n{}\n\n{}", dir.display(), e))?;
    let mut out = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let md = match e.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = md.is_dir();
        let size = if is_dir { 0 } else { md.len() };
        let modified = md.modified().map(util::system_time_string).unwrap_or_default();
        let mut entry = Entry {
            name,
            path: path.to_string_lossy().to_string(),
            is_dir,
            size,
            packed: 0,
            modified,
            crc: attr_string(&path),
            method: String::new(),
        };
        entry.method = type_label(&entry);
        out.push(entry);
    }
    out.sort_by(|a, b| {
        if a.is_dir != b.is_dir {
            return if a.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        a.name.to_lowercase().cmp(&b.name.to_lowercase())
    });
    Ok(out)
}

fn project_entries(entries: &[Entry], inner: &str) -> Vec<Entry> {
    use std::collections::BTreeMap;
    let prefix = if inner.trim_matches('/').is_empty() {
        String::new()
    } else {
        format!("{}/", inner.trim_matches('/'))
    };
    let mut map: BTreeMap<String, Entry> = BTreeMap::new();
    for e in entries {
        let path = e.path.trim_end_matches('/');
        if !path.starts_with(&prefix) {
            continue;
        }
        let rest = &path[prefix.len()..];
        if rest.is_empty() {
            continue;
        }
        let first = rest.split('/').next().unwrap_or(rest).to_string();
        if rest.contains('/') {
            map.entry(first.clone()).or_insert(Entry {
                name: first.clone(),
                path: format!("{}{}", prefix, first),
                is_dir: true,
                size: 0,
                packed: 0,
                modified: String::new(),
                crc: String::new(),
                method: String::new(),
            });
        } else {
            let mut copy = e.clone();
            copy.name = first;
            map.insert(copy.name.clone(), copy);
        }
    }
    let mut out: Vec<Entry> = map.into_values().collect();
    out.sort_by(|a, b| {
        if a.is_dir != b.is_dir {
            return if a.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        a.name.to_lowercase().cmp(&b.name.to_lowercase())
    });
    out
}

fn temp_dir_for(archive_path: &Path) -> PathBuf {
    let stem = archive_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "archive".into());
    std::env::temp_dir().join("WinrarX").join(stem)
}

pub unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> isize {
    let app_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if msg == WM_DESTROY {
        if !app_ptr.is_null() {
            let mut app = Box::from_raw(app_ptr);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            KillTimer(hwnd, TIMER_TREE);
            if !app.small_icons.is_null() {
                ImageList_Destroy(app.small_icons);
            }
            if !app.tb_icons.is_null() {
                ImageList_Destroy(app.tb_icons);
            }
            if !app.font.is_null() {
                DeleteObject(app.font as _);
            }
            if !app.icon.is_null() {
                DestroyIcon(app.icon);
            }
            if !app.up_icon.is_null() {
                DestroyIcon(app.up_icon);
            }
            let brushes = std::mem::replace(&mut app.brushes, make_brushes(app.pal));
            drop_brushes(brushes);
        }
        PostQuitMessage(0);
        return 0;
    }
    if app_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *app_ptr;
    match msg {
        WM_SIZE => {
            app.layout();
            0
        }
        WM_COMMAND => {
            let id = (wp & 0xffff) as u32;
            if id == 900 {
                app.navigate_up();
            } else if id == 901 {
                // address edit: Enter is handled below through WM_KEYDOWN in the main window
            } else {
                app.do_command(id);
            }
            0
        }
        WM_NOTIFY => {
            let hdr = &*(lp as *const NMHDR);
            if hdr.hwndFrom == app.toolbar && hdr.code == NM_CUSTOMDRAW {
                app.toolbar_custom_draw(lp)
            } else {
                app.handle_notify(lp);
                0
            }
        }
        WM_DROPFILES => {
            app.on_drop(lp as HDROP);
            0
        }
        WM_PAINT => {
            app.paint_frame();
            0
        }
        WM_ERASEBKGND => {
            let hdc = wp as winapi::shared::windef::HDC;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, app.brushes.window);
            1
        }
        WM_TIMER => {
            if wp == TIMER_TREE {
                app.tree_tick();
            }
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let hdc = wp as winapi::shared::windef::HDC;
            SetTextColor(hdc, app.pal.text());
            SetBkColor(hdc, app.pal.field());
            app.brushes.field as isize
        }
        WM_DRAWITEM => {
            app.draw_owner_button(lp);
            1
        }
        WM_LBUTTONDOWN => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            if y >= app.content_top {
                let on_handle = if app.tree_visible {
                    x >= app.tree_width && x <= app.tree_width + 8
                } else {
                    x >= 0 && x < 8
                };
                if on_handle {
                    app.split_press = true;
                    app.split_down_x = x;
                    SetCapture(hwnd);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if app.split_press && app.tree_visible {
                let x = (lp & 0xffff) as i16 as i32;
                if (x - app.split_down_x).abs() > 3 {
                    let mut rc: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rc);
                    app.dragging_split = true;
                    app.tree_width = x.clamp(140, (rc.right - 320).max(160));
                    app.layout();
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if app.split_press {
                let dragged = app.dragging_split;
                let was_visible = app.tree_visible;
                app.split_press = false;
                app.dragging_split = false;
                ReleaseCapture();
                if dragged {
                    prefs::set("TreeWidth", app.tree_width as u32);
                } else {
                    app.set_tree_visible(!was_visible);
                }
            }
            0
        }
        WM_SETCURSOR => {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            ScreenToClient(hwnd, &mut pt);
            let on_handle = if app.tree_visible {
                pt.x >= app.tree_width && pt.x <= app.tree_width + 8
            } else {
                pt.x >= 0 && pt.x < 8
            };
            if on_handle && pt.y >= app.content_top && pt.y < rc.bottom - app.status_h {
                SetCursor(app.hcursor_split);
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lp as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = 760;
            mmi.ptMinTrackSize.y = 460;
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

