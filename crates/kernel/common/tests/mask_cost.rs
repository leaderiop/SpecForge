//! What one mask costs (D-28(5)): time and memory linear in the text, whatever escapes it holds. Before, a braced
//! `\u{` looked for its `}` to the end of the text (a line of them cost quadratic time: 186 s for a 3 MB `.spec` line,
//! 0.26 s on f45e4f645), and every reading was built at once with a 16-byte range per byte (302 MB for one mask of a
//! 10 MB line holding a backslash and a percent-escape, 33 MB plain). The bounds are the cost of a line with no escape
//! (f45e4f645's cost for any line, which read no backslash): processor time within a fixed factor of it, and at most
//! two texts of the input's length held at once (a reading and the decoded text it reads, or the output). The global allocator below counts the bytes each thread holds, so other tests of
//! this binary running beside it count nothing here.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Duration;

use specforge_common::remedy::printable;

/// Counts the bytes each thread allocated and has not freed, and the most it held.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn held_by(delta: isize) {
    // During thread teardown the counters may be gone: nothing to count then.
    let _ = HELD.try_with(|held| {
        let now = held.get() + delta;
        held.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

// SAFETY: every method forwards to `System` unchanged; the counters only read the sizes they are given.
#[expect(
    unsafe_code,
    reason = "a counting allocator: every method forwards to System with the caller's layout and pointer unchanged"
)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            held_by(layout.size() as isize);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            held_by(layout.size() as isize);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        held_by(-(layout.size() as isize));
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            held_by(new_size as isize - layout.size() as isize);
        }
        new
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// The processor time this thread has used: what other tests and builds running beside it do not move.
#[cfg(unix)]
fn spent() -> Duration {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid `timespec` the call writes; the clock id is a constant libc defines.
    #[expect(
        unsafe_code,
        reason = "the thread's processor clock, which std does not read: one call that writes a local timespec"
    )]
    let read = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    assert_eq!(read, 0, "the thread's processor clock reads");
    Duration::new(
        u64::try_from(now.tv_sec).expect("a clock's seconds are not negative"),
        u32::try_from(now.tv_nsec).expect("a clock's nanoseconds fit"),
    )
}

/// Where no thread clock is read: the time since the first reading, the least of several runs taken.
#[cfg(not(unix))]
fn spent() -> Duration {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed()
}

/// One mask of `text` through the display door, three times: the least time one took, and the most bytes one held
/// beyond what this thread held before (its output included).
fn masked(text: &str) -> (Duration, usize) {
    let (mut least, mut most) = (Duration::MAX, 0);
    for _ in 0..3 {
        let before = HELD.with(Cell::get);
        PEAK.with(|peak| peak.set(before));
        let started = spent();
        let shown = printable(text);
        least = least.min(spent() - started);
        let peak = PEAK.with(Cell::get) - before;
        drop(shown);
        most = most.max(usize::try_from(peak).expect("the peak is at least what was held before"));
    }
    (least, most)
}

/// Lines no longer than a plain one cost, by escape shape: each against a plain line of the same length, in the
/// processor time of this thread (on Unix), so a loaded machine moves neither reading.
#[test]
fn one_mask_costs_time_and_memory_linear_in_the_text_whatever_escapes_it_holds() {
    const MB: usize = 1 << 20;
    let lines = [
        ("1,000,000 `\\u{`", "\\u{".repeat(1_000_000)),
        ("1,000,000 backslashes", "\\".repeat(1_000_000)),
        (
            "10 MB of a backslash and a percent-escape",
            "a\\%41".repeat(2 * MB),
        ),
        ("10 MB of `\\t` pairs", "\\t".repeat(5 * MB)),
        ("10 MB of `%5Cu{` and `^I`", "%5Cu{^I".repeat(10 * MB / 7)),
    ];
    let mut readings = Vec::new();
    for (name, line) in &lines {
        let plain = "a".repeat(line.len());
        let (plain_time, plain_held) = masked(&plain);
        let (time, held) = masked(line);
        readings.push(format!(
            "{name}: {} bytes, {time:?} and {held} bytes held (plain {plain_time:?}, {plain_held})",
            line.len()
        ));
        // Linear: within a fixed factor of a plain line's time (a quadratic reading of 1,000,000 `\u{` is thousands
        // of times slower), with a floor for a plain line too fast to time.
        let bound = (plain_time * 60).max(Duration::from_millis(250));
        assert!(time <= bound, "{readings:#?}");
        // At most two texts of the input's length at once: the decoded text and its reading, or the output.
        assert!(held <= 2 * line.len() + MB, "{readings:#?}");
    }
    eprintln!("{readings:#?}");
}
