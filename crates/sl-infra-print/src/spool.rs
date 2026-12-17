//! Windows spooler delivery (F19-FR-001): sends bytes to a printer queue with the
//! `RAW` data type, so ESC/P and ESC/POS reach the printer unchanged.
//!
//! This is the only module in the workspace that uses `unsafe` code. The crate
//! denies `unsafe_code` (see `Cargo.toml`); this module is the one scoped
//! exception. Every call goes through `winspool.drv`; the handle is opened and
//! closed in one function, and no error message carries the printer name or the
//! document.

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use windows_sys::Win32::Graphics::Printing::{
    ClosePrinter, DOC_INFO_1W, EndDocPrinter, EndPagePrinter, OpenPrinterW, PRINTER_HANDLE,
    StartDocPrinterW, StartPagePrinter, WritePrinter,
};

/// Why a RAW send failed. Carries no printer or document detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpoolError {
    /// The queue name is unknown or cannot be opened.
    OpenFailed,
    /// The spooler refused to start the document or page.
    StartFailed,
    /// The spooler stopped accepting bytes part way.
    WriteFailed,
}

/// UTF-16, NUL-terminated, as the Win32 `W` functions expect.
fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/// Send `bytes` to the printer queue `queue` as one RAW document named `doc_name`.
///
/// # Errors
/// [`SpoolError`] when the queue cannot be opened, the document cannot start, or
/// the spooler stops taking bytes.
pub fn send_raw(queue: &str, doc_name: &str, bytes: &[u8]) -> Result<(), SpoolError> {
    let name = wide(queue);
    let mut handle = PRINTER_HANDLE {
        Value: ptr::null_mut(),
    };
    // SAFETY: `name` is a NUL-terminated UTF-16 buffer alive for the call, the
    // defaults pointer may be null, and `handle` is a valid out-pointer.
    let opened = unsafe { OpenPrinterW(name.as_ptr(), &mut handle, ptr::null()) };
    if opened == 0 || handle.Value.is_null() {
        return Err(SpoolError::OpenFailed);
    }
    let result = send_on(handle, doc_name, bytes);
    // SAFETY: `handle` was returned by OpenPrinterW and is closed exactly once.
    unsafe {
        ClosePrinter(handle);
    }
    result
}

/// The document, page and byte writes on an open printer handle.
fn send_on(handle: PRINTER_HANDLE, doc_name: &str, bytes: &[u8]) -> Result<(), SpoolError> {
    let mut doc = wide(doc_name);
    let mut datatype = wide("RAW");
    let info = DOC_INFO_1W {
        pDocName: doc.as_mut_ptr(),
        pOutputFile: ptr::null_mut(),
        pDatatype: datatype.as_mut_ptr(),
    };
    // SAFETY: `info` and the buffers it points to live until the call returns;
    // level 1 matches DOC_INFO_1W.
    let job = unsafe { StartDocPrinterW(handle, 1, &info) };
    if job == 0 {
        return Err(SpoolError::StartFailed);
    }
    // SAFETY: `handle` is open and inside a document.
    let page_started = unsafe { StartPagePrinter(handle) } != 0;
    let result = if page_started {
        let written = write_all(handle, bytes);
        // SAFETY: the page was started above.
        unsafe {
            EndPagePrinter(handle);
        }
        written
    } else {
        Err(SpoolError::StartFailed)
    };
    // SAFETY: the document was started above; it is ended whatever happened.
    unsafe {
        EndDocPrinter(handle);
    }
    result
}

/// Write every byte, looping while the spooler takes them in pieces.
fn write_all(handle: PRINTER_HANDLE, bytes: &[u8]) -> Result<(), SpoolError> {
    let mut offset = 0usize;
    while offset < bytes.len() {
        let chunk = &bytes[offset..];
        let len = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
        let mut written: u32 = 0;
        // SAFETY: `chunk` is valid for `len` bytes for the duration of the call and
        // `written` is a valid out-pointer.
        let ok = unsafe { WritePrinter(handle, chunk.as_ptr().cast(), len, &mut written) };
        if ok == 0 || written == 0 {
            return Err(SpoolError::WriteFailed);
        }
        offset += usize::try_from(written).unwrap_or(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f19_fr_001_wide_names_are_nul_terminated_utf16() {
        let w = wide("POS-80");
        assert_eq!(w.last(), Some(&0));
        assert_eq!(w.len(), "POS-80".len() + 1);
    }
}
