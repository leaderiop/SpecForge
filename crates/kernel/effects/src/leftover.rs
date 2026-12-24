//! What this process must not leave on the disk when it is stopped half-way: a lock it holds, a file it handed to a
//! hook. Each is listed here while it is there, so that the host's signal handler, which runs no destructor, removes it
//! as git does its locks. A short change that a stop would leave half-made is done [`whole`]: the stop waits for it.

use std::ffi::{CString, c_char};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicPtr, AtomicUsize, Ordering};

/// How many are listed at once. shortcut: one past this many is removed when it is dropped and not by a signal; raise it
/// when the host holds that many files at once.
const SLOTS: usize = 64;

/// The paths listed; null is a free slot. A path is never freed: the handler may be reading it.
static LISTED: [AtomicPtr<c_char>; SLOTS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];

/// How many [`whole`] changes are being made.
static BUSY: AtomicUsize = AtomicUsize::new(0);
/// The signal that waits for them; 0 for none.
static WAITING: AtomicI32 = AtomicI32::new(0);
/// What ends the host of a signal that waited.
static END: OnceLock<fn(i32)> = OnceLock::new();

/// Each path listed now, NUL-terminated: only atomics, so a signal handler may ask.
pub fn each(mut found: impl FnMut(*const c_char)) {
    for slot in &LISTED {
        let path = slot.load(Ordering::Acquire);
        if !path.is_null() {
            found(path);
        }
    }
}

/// The host's signals that wait for a [`whole`] change are ended by `end`.
pub fn ended_by(end: fn(i32)) {
    let _ = END.set(end);
}

/// Whether `signal` waits for a [`whole`] change to be made; a second one never waits. Only atomics, so a signal
/// handler may ask.
pub fn waits(signal: i32) -> bool {
    if !busy() || END.get().is_none() || WAITING.swap(signal, Ordering::SeqCst) != 0 {
        return false;
    }
    // The change may have ended between the two: whoever takes the signal back ends the host.
    busy() || WAITING.swap(0, Ordering::SeqCst) == 0
}

/// Whether a [`whole`] change is being made.
pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst) > 0
}

/// `change` made to its end though the host is told to stop meanwhile: for one whose half is worse than a late stop (a
/// commit and its index, a lock another library makes and removes). It runs no program, and a second signal ends it.
pub fn whole<T>(change: impl FnOnce() -> T) -> T {
    struct Whole;
    impl Drop for Whole {
        fn drop(&mut self) {
            if BUSY.fetch_sub(1, Ordering::SeqCst) == 1 {
                let signal = WAITING.swap(0, Ordering::SeqCst);
                if let Some(end) = END.get()
                    && signal != 0
                {
                    end(signal);
                }
            }
        }
    }
    BUSY.fetch_add(1, Ordering::SeqCst);
    let _whole = Whole;
    change()
}

/// A file or a directory this process made, listed until this is dropped or [`Leftover::kept`].
#[derive(Debug)]
pub struct Leftover {
    path: PathBuf,
    slot: Option<usize>,
    /// Removed when it is dropped; else another removes it.
    removed: bool,
}

impl Leftover {
    /// What is at `path`, just made by this process: removed when this is dropped.
    pub fn at(path: &Path) -> Self {
        let mut made = Self::listed(path);
        made.removed = true;
        made
    }

    /// What is at `path`, which a library made for this process and removes: only a signal removes it here.
    pub fn listed(path: &Path) -> Self {
        let slot = CString::new(path.as_os_str().as_encoded_bytes())
            .ok()
            .and_then(|text| {
                let text = text.into_raw();
                LISTED.iter().position(|slot| {
                    slot.compare_exchange(
                        std::ptr::null_mut(),
                        text,
                        Ordering::AcqRel,
                        Ordering::Relaxed,
                    )
                    .is_ok()
                })
            });
        Leftover {
            path: path.to_path_buf(),
            slot,
            removed: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Moved elsewhere: nothing is removed any more.
    pub fn kept(mut self) {
        self.removed = false;
    }
}

impl Drop for Leftover {
    fn drop(&mut self) {
        // Off the list before the path is free for another process, so a signal never removes what that one makes there;
        // and one that comes between the two waits.
        whole(|| {
            if let Some(slot) = self.slot.take() {
                LISTED[slot].store(std::ptr::null_mut(), Ordering::Release);
            }
            if self.removed && std::fs::remove_file(&self.path).is_err() {
                let _ = std::fs::remove_dir_all(&self.path);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test's unwrap is its assertion")]

    use super::*;

    #[expect(unsafe_code, reason = "reading a path this test listed")]
    fn listed(path: &Path) -> bool {
        let mut found = false;
        each(|at| {
            // SAFETY: a listed path is a NUL-terminated text that is never freed.
            let at = unsafe { std::ffi::CStr::from_ptr(at) };
            found |= at.to_string_lossy() == path.to_string_lossy();
        });
        found
    }

    #[test]
    fn what_is_dropped_is_removed_and_what_is_kept_stays() {
        let dir = tempfile::tempdir().unwrap();
        let [file, folder, kept, theirs] = ["a", "b", "c", "d"].map(|name| dir.path().join(name));
        std::fs::write(&file, "x").unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("in"), "x").unwrap();
        std::fs::write(&kept, "x").unwrap();
        std::fs::write(&theirs, "x").unwrap();
        let held = [
            Leftover::at(&file),
            Leftover::at(&folder),
            Leftover::listed(&theirs),
        ];
        assert!(listed(&file) && listed(&folder) && listed(&theirs));
        Leftover::at(&kept).kept();
        drop(held);
        assert!(!file.exists() && !folder.exists() && kept.exists() && theirs.exists());
        assert!(
            ![&file, &folder, &kept, &theirs]
                .into_iter()
                .any(|path| listed(path))
        );
    }

    /// One test for the three: they share the process's one signal state.
    #[test]
    fn a_signal_waits_for_a_whole_change_and_a_second_one_does_not() {
        static ENDED: AtomicI32 = AtomicI32::new(0);
        assert!(!waits(15), "nothing to wait for");
        ended_by(|signal| ENDED.store(signal, Ordering::SeqCst));
        let made = whole(|| {
            assert!(waits(15));
            assert_eq!(
                ENDED.load(Ordering::SeqCst),
                0,
                "the change is not made yet"
            );
            assert!(!waits(2), "a second one ends the host at once");
            7
        });
        assert_eq!((made, ENDED.load(Ordering::SeqCst)), (7, 2));
        assert!(!waits(15) && !busy());
    }
}
