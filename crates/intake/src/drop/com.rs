//! The Windows side: a drop target in place of the kit's, which only knows files that are there already.

use super::{described, picture_of};
use crate::Incoming;
use groschen_model::rules::MAX_FILE;
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::{E_POINTER, HWND, POINT, POINTL, S_OK};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, ISequentialStream, IStream, STGMEDIUM, STREAM_SEEK_SET, TYMED, TYMED_HGLOBAL, TYMED_ISTORAGE, TYMED_ISTREAM};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleGetClipboard, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{CFSTR_FILECONTENTS, CFSTR_FILEDESCRIPTORA, CFSTR_FILEDESCRIPTORW, CLSID_DragDropHelper, DragQueryFileW, HDROP, IDropTargetHelper};
use windows::core::{PCWSTR, Ref, Result, implement, w};

/// What happens above the window. Positions in pixels of the window.
#[derive(Debug)]
pub enum Event {
    Over { x: i32, y: i32 },
    Left,
    /// The error is for the person.
    Dropped { x: i32, y: i32, files: std::result::Result<Vec<Incoming>, String> },
}

fn format(name: PCWSTR) -> u16 {
    // SAFETY: a constant string
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

fn wanted(cf: u16, index: i32, tymed: TYMED) -> FORMATETC {
    FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: index, tymed: tymed.0 as u32 }
}

fn has(d: &IDataObject, f: &FORMATETC) -> bool {
    // SAFETY: `f` outlives the call
    unsafe { d.QueryGetData(f) == S_OK }
}

/// Frees what another program has handed over, however we leave.
struct Medium(STGMEDIUM);

impl Drop for Medium {
    fn drop(&mut self) {
        // SAFETY: it came from `GetData` and is released once
        unsafe { ReleaseStgMedium(&mut self.0) }
    }
}

impl Medium {
    fn get(d: &IDataObject, f: &FORMATETC) -> Option<Self> {
        // SAFETY: `f` outlives the call
        unsafe { d.GetData(f) }.ok().map(Self)
    }

    /// The bytes, at most `size` of them if the program said how many there are.
    fn bytes(&self, size: Option<u64>) -> Option<Vec<u8>> {
        // SAFETY: `tymed` says which field of the union is the valid one; the memory is only read while it is locked
        unsafe {
            match TYMED(self.0.tymed as i32) {
                TYMED_HGLOBAL => {
                    let h = self.0.u.hGlobal;
                    let p = GlobalLock(h);
                    if p.is_null() {
                        return None;
                    }
                    // memory is handed out in steps, so it may be longer than the file
                    let len = (GlobalSize(h) as u64).min(size.unwrap_or(u64::MAX)).min(MAX_FILE + 1);
                    let out = std::slice::from_raw_parts(p.cast::<u8>(), len as usize).to_vec();
                    GlobalUnlock(h).ok();
                    Some(out)
                }
                TYMED_ISTREAM => read(self.0.u.pstm.as_ref()?),
                _ => None,
            }
        }
    }
}

fn read(s: &IStream) -> Option<Vec<u8>> {
    // some leave it at the end; those that cannot seek are at the beginning
    unsafe { s.Seek(0, STREAM_SEEK_SET, None) }.ok();
    let s: &ISequentialStream = s;
    let (mut out, mut buf) = (vec![], vec![0u8; 256 * 1024]);
    loop {
        let mut n = 0;
        // SAFETY: the buffer is as long as said
        unsafe { s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) }.ok().ok()?;
        if n == 0 {
            return Some(out);
        }
        out.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
        // what is too large is refused later, with its name
        if out.len() as u64 > MAX_FILE {
            return Some(out);
        }
    }
}

/// Whether there is anything in it for us.
fn useful(d: &IDataObject) -> bool {
    let one = |cf| has(d, &wanted(cf, -1, TYMED_HGLOBAL));
    one(CF_HDROP.0) || one(format(CFSTR_FILEDESCRIPTORW)) || one(format(CFSTR_FILEDESCRIPTORA)) || one(format(w!("PNG"))) || one(CF_DIB.0)
}

/// Everything that can be a file in it.
pub fn files_in(d: &IDataObject) -> std::result::Result<Vec<Incoming>, String> {
    let global = |cf| Medium::get(d, &wanted(cf, -1, TYMED_HGLOBAL));
    if let Some(m) = global(CF_HDROP.0) {
        // SAFETY: the format says that this is a list of files
        let paths = paths(HDROP(unsafe { m.0.u.hGlobal }.0));
        if !paths.is_empty() {
            return Ok(paths);
        }
    }
    for (cf, wide) in [(CFSTR_FILEDESCRIPTORW, true), (CFSTR_FILEDESCRIPTORA, false)] {
        let Some(list) = global(format(cf)).and_then(|m| m.bytes(None)) else { continue };
        let (mut out, mut failed) = (vec![], None);
        for f in described(&list, wide) {
            let content = Medium::get(d, &wanted(format(CFSTR_FILECONTENTS), f.index as i32, TYMED(TYMED_ISTREAM.0 | TYMED_HGLOBAL.0 | TYMED_ISTORAGE.0)));
            match content {
                // a whole mail, not one of its files
                Some(m) if m.0.tymed == TYMED_ISTORAGE.0 as u32 => failed = Some(format!("„{}“ ist eine E-Mail. Bitte den Anhang hinzufügen.", f.name)),
                Some(m) => match m.bytes(f.size) {
                    Some(data) => out.push(Incoming::Data { name: f.name, data }),
                    None => failed = Some(format!("„{}“ kam nicht vollständig an.", f.name)),
                },
                None => failed = Some(format!("„{}“ kam nicht vollständig an.", f.name)),
            }
        }
        match failed {
            Some(e) if out.is_empty() => return Err(e),
            _ if !out.is_empty() => return Ok(out),
            _ => {}
        }
    }
    let picture = |data| Ok(vec![Incoming::Data { name: "Bild.png".into(), data }]);
    if let Some(data) = global(format(w!("PNG"))).and_then(|m| m.bytes(None)) {
        return picture(data);
    }
    if let Some(data) = global(CF_DIB.0).and_then(|m| m.bytes(None)).and_then(|b| picture_of(&b)) {
        return picture(data);
    }
    Err("Darin ist keine Datei.".into())
}

fn paths(h: HDROP) -> Vec<Incoming> {
    // SAFETY: `h` is valid as long as its medium; the buffers are as long as asked for
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let n = DragQueryFileW(h, i, Some(&mut name)) as usize;
                use std::os::windows::ffi::OsStringExt as _;
                Incoming::Path(std::ffi::OsString::from_wide(&name[..n]).into())
            })
            .collect()
    }
}

/// What was copied in another program, if there are files or a picture in it. Files of a mail, too.
pub fn pasted() -> Option<std::result::Result<Vec<Incoming>, String>> {
    // SAFETY: the thread of the window has OLE
    let d = unsafe { OleGetClipboard() }.ok()?;
    useful(&d).then(|| files_in(&d))
}

#[implement(IDropTarget)]
struct Target {
    window: HWND,
    tell: RefCell<Box<dyn FnMut(Event)>>,
    useful: Cell<bool>,
    /// Draws what is dragged beside the pointer.
    ghost: Option<IDropTargetHelper>,
}

/// From now on `tell` hears what is dragged onto the window. Call it on the window's thread, which must have OLE.
pub fn take_over(window: isize, tell: impl FnMut(Event) + 'static) -> Result<()> {
    let window = HWND(window as _);
    // SAFETY: the window belongs to this thread
    unsafe {
        let ghost = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { window, tell: RefCell::new(Box::new(tell)), useful: Cell::new(false), ghost }.into();
        // the kit's own; there can only be one
        RevokeDragDrop(window).ok();
        RegisterDragDrop(window, &t)
    }
}

impl Target {
    fn say(&self, e: Event) {
        // COM may call again while one call is not finished
        if let Ok(mut f) = self.tell.try_borrow_mut() {
            f(e);
        }
    }

    fn place(&self, p: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: p.x, y: p.y };
        // SAFETY: `p` is valid for the call
        unsafe { ScreenToClient(self.window, &mut p) }.ok().ok();
        (p.x, p.y)
    }

    fn effect(&self, e: *mut DROPEFFECT) -> DROPEFFECT {
        let v = if self.useful.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        if !e.is_null() {
            // SAFETY: not null, and the caller waits for it
            unsafe { *e = v };
        }
        v
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let d = d.ok()?;
        self.useful.set(useful(d));
        let e = self.effect(effect);
        if let Some(g) = &self.ghost {
            unsafe { g.DragEnter(self.window, d, &POINT { x: at.x, y: at.y }, e) }.ok();
        }
        if self.useful.get() {
            let (x, y) = self.place(at);
            self.say(Event::Over { x, y });
        }
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let e = self.effect(effect);
        if let Some(g) = &self.ghost {
            unsafe { g.DragOver(&POINT { x: at.x, y: at.y }, e) }.ok();
        }
        if self.useful.get() {
            let (x, y) = self.place(at);
            self.say(Event::Over { x, y });
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(g) = &self.ghost {
            unsafe { g.DragLeave() }.ok();
        }
        self.say(Event::Left);
        Ok(())
    }

    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let d = d.as_ref().ok_or(E_POINTER)?;
        self.useful.set(useful(d));
        let e = self.effect(effect);
        if let Some(g) = &self.ghost {
            unsafe { g.Drop(d, &POINT { x: at.x, y: at.y }, e) }.ok();
        }
        let (x, y) = self.place(at);
        // now, because the other program takes it back as soon as this returns
        self.say(Event::Dropped { x, y, files: files_in(d) });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drop::tests::group;
    use std::mem::ManuallyDrop;
    use std::rc::Rc;
    use std::sync::{Mutex, PoisonError};
    use windows::Win32::Foundation::{DV_E_FORMATETC, DV_E_LINDEX, E_NOTIMPL, HGLOBAL, OLE_E_ADVISENOTSUPPORTED};
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{IAdviseSink, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM_0};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    use windows::core::{BOOL, HRESULT};

    /// Hands over like a mail program: descriptions first, contents by number, the first as a stream.
    #[implement(IDataObject)]
    struct Mail {
        files: Vec<(&'static str, Vec<u8>)>,
        paths: Option<&'static str>,
        /// A mail itself comes as storage.
        whole: bool,
    }

    fn memory(data: &[u8]) -> HGLOBAL {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).unwrap();
            std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(h).cast(), data.len());
            GlobalUnlock(h).ok();
            h
        }
    }

    fn global(data: &[u8]) -> STGMEDIUM {
        STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: memory(data) }, pUnkForRelease: ManuallyDrop::new(None) }
    }

    impl IDataObject_Impl for Mail_Impl {
        fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
            let f = unsafe { &*f };
            if let (Some(p), true) = (self.paths, f.cfFormat == CF_HDROP.0) {
                // DROPFILES: where the list begins, a point, two flags of which the second says UTF-16
                let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
                b.extend(p.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
                return Ok(global(&b));
            }
            if self.paths.is_none() && f.cfFormat == format(CFSTR_FILEDESCRIPTORW) {
                let list: Vec<_> = self.files.iter().map(|(n, d)| (*n, Some(d.len() as u64), false)).collect();
                return Ok(global(&group(&list, true)));
            }
            if f.cfFormat == format(CFSTR_FILECONTENTS) {
                let (_, data) = self.files.get(f.lindex as usize).ok_or(DV_E_LINDEX)?;
                if self.whole {
                    return Ok(STGMEDIUM { tymed: TYMED_ISTORAGE.0 as u32, u: STGMEDIUM_0 { pstg: ManuallyDrop::new(None) }, pUnkForRelease: ManuallyDrop::new(None) });
                }
                if f.lindex > 0 {
                    return Ok(global(data));
                }
                let s = unsafe { CreateStreamOnHGlobal(memory(data), true)? };
                // at the end, where whoever wrote it has left it
                unsafe { s.Seek(0, windows::Win32::System::Com::STREAM_SEEK_END, None)? };
                return Ok(STGMEDIUM { tymed: TYMED_ISTREAM.0 as u32, u: STGMEDIUM_0 { pstm: ManuallyDrop::new(Some(s)) }, pUnkForRelease: ManuallyDrop::new(None) });
            }
            Err(DV_E_FORMATETC.into())
        }
        fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
            let cf = unsafe { (*f).cfFormat };
            let yes = if self.paths.is_some() { cf == CF_HDROP.0 } else { !self.files.is_empty() && cf == format(CFSTR_FILEDESCRIPTORW) };
            if yes { S_OK } else { DV_E_FORMATETC }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
            E_NOTIMPL
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
            Err(E_NOTIMPL.into())
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
    }

    /// Drags `m` over a target and lets go: what the source is told, and what we hear.
    fn drag(m: Mail) -> (DROPEFFECT, Vec<Event>) {
        // The helper that draws beside the pointer crashes when several threads use it at once. The app has one
        // thread with a window, the tests have to take turns.
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        unsafe { OleInitialize(None).ok() };
        let heard = Rc::new(RefCell::new(vec![]));
        let h = heard.clone();
        let ghost = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
        let t: IDropTarget = Target { window: HWND::default(), tell: RefCell::new(Box::new(move |e| h.borrow_mut().push(e))), useful: Cell::new(false), ghost }.into();
        let d: IDataObject = m.into();
        let (at, mut effect) = (POINTL { x: 30, y: 40 }, DROPEFFECT_COPY);
        unsafe {
            t.DragEnter(&d, MODIFIERKEYS_FLAGS(0), at, &mut effect).unwrap();
            t.DragOver(MODIFIERKEYS_FLAGS(0), at, &mut effect).unwrap();
            if effect == DROPEFFECT_NONE {
                t.DragLeave().unwrap();
            } else {
                t.Drop(&d, MODIFIERKEYS_FLAGS(0), at, &mut effect).unwrap();
            }
        }
        drop((t, d));
        unsafe { OleUninitialize() };
        (effect, Rc::try_unwrap(heard).unwrap().into_inner())
    }

    fn files(e: Vec<Event>) -> std::result::Result<Vec<Incoming>, String> {
        match e.into_iter().last() {
            Some(Event::Dropped { files, .. }) => files,
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn attachments_of_a_mail_arrive_whole() {
        let large: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        let (effect, heard) = drag(Mail { files: vec![("Rechnung.pdf", large.clone()), ("Foto.jpg", b"kurz".to_vec())], paths: None, whole: false });
        assert_eq!(effect, DROPEFFECT_COPY);
        assert!(matches!(heard[0], Event::Over { .. }));
        assert_eq!(files(heard).unwrap(), [Incoming::Data { name: "Rechnung.pdf".into(), data: large }, Incoming::Data { name: "Foto.jpg".into(), data: b"kurz".to_vec() }]);
    }

    #[test]
    fn files_from_the_explorer_arrive_as_paths() {
        let (_, heard) = drag(Mail { files: vec![], paths: Some(r"C:\Belege\Märkte\Taxi.jpg"), whole: false });
        assert_eq!(files(heard).unwrap(), [Incoming::Path(r"C:\Belege\Märkte\Taxi.jpg".into())]);
    }

    #[test]
    fn a_whole_mail_is_refused_with_the_reason() {
        let (_, heard) = drag(Mail { files: vec![("AW Hotel.msg", vec![])], paths: None, whole: true });
        assert!(files(heard).unwrap_err().contains("Anhang"));
    }

    #[test]
    fn nothing_useful_is_not_accepted() {
        let (effect, heard) = drag(Mail { files: vec![], paths: None, whole: false });
        assert_eq!(effect, DROPEFFECT_NONE);
        assert!(matches!(heard[..], [Event::Left]), "{heard:?}");
    }
}
