//! What one mask costs (D-28(5)): time and memory linear in the text, whatever escapes it holds. Before, a braced
//! `\u{` looked for its `}` to the end of the text (a line of them cost quadratic time: 186 s for a 3 MB `.spec` line,
//! 0.26 s on f45e4f645), and every reading was built at once with a 16-byte range per byte (302 MB for one mask of a
//! 10 MB line holding a backslash and a percent-escape, 33 MB plain). The bounds are the cost of a line with no escape
//! (f45e4f645's cost for any line, which read no backslash): processor time within a fixed factor of it, and at most
//! two texts of the input's length held at once (a reading and the decoded text it reads, or the output), on a line
//! dense with credentials too (D-29(5): what each reading finds is merged in as it is found, two bits a byte, where
//! each reading's list of ranges was held). The global allocator below counts the bytes each thread holds, so other
//! tests of this binary running beside it count nothing here.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Duration;

use specforge_common::remedy::{Reader, printable};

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

/// One mask of `text` through the display door, three times: the least time one took, the most bytes one held beyond
/// what this thread held before (its output included), and the length of what it wrote.
fn masked(text: &str) -> (Duration, usize, usize) {
    let (mut least, mut most, mut written) = (Duration::MAX, 0, 0);
    for _ in 0..3 {
        let before = HELD.with(Cell::get);
        PEAK.with(|peak| peak.set(before));
        let started = spent();
        let shown = printable(text);
        least = least.min(spent() - started);
        let peak = PEAK.with(Cell::get) - before;
        written = shown.to_string().len();
        drop(shown);
        most = most.max(usize::try_from(peak).expect("the peak is at least what was held before"));
    }
    (least, most, written)
}

/// Lines no longer than a plain one cost, by escape shape: each against a plain line of the same length, in the
/// processor time of this thread (on Unix), so a loaded machine moves neither reading.
/// Each 10 MB line is a test of its own, so each stays well inside the runner's time limit on a loaded machine.
#[test]
fn one_mask_costs_time_and_memory_linear_in_the_text_whatever_escapes_it_holds() {
    bounded(&[
        ("1,000,000 `\\u{`", "\\u{".repeat(1_000_000)),
        ("1,000,000 backslashes", "\\".repeat(1_000_000)),
    ]);
}

#[test]
fn one_mask_of_a_line_of_backslashes_and_percent_escapes_costs_as_a_plain_line_does() {
    bounded(&[(
        "10 MB of a backslash and a percent-escape",
        "a\\%41".repeat(2 * (1 << 20)),
    )]);
}

#[test]
fn one_mask_of_a_line_of_tab_escapes_costs_as_a_plain_line_does() {
    bounded(&[("10 MB of `\\t` pairs", "\\t".repeat(5 * (1 << 20)))]);
}

#[test]
fn one_mask_of_a_line_of_percent_escaped_backslashes_costs_as_a_plain_line_does() {
    bounded(&[(
        "10 MB of `%5Cu{` and `^I`",
        "%5Cu{^I".repeat(10 * (1 << 20) / 7),
    )]);
}

/// A line of terminal escapes costs as a plain line does (D-33(5)): one control sequence of 3 MB of parameters and no
/// final byte, and lines of introducers, each read three ways. A test of its own, as each dense line is.
#[test]
fn one_mask_of_a_line_of_terminal_escapes_costs_as_a_plain_line_does() {
    const MB: usize = 1 << 20;
    bounded(&[
        (
            "3 MB of `ESC[` and its parameters",
            format!("\u{1b}[{}", "1;".repeat(3 * MB / 2)),
        ),
        ("3 MB of `\\e[1(`", "\\e[1(".repeat(3 * MB / 5)),
        ("3 MB of `ESC ESC (`", "\u{1b}\u{1b}(".repeat(MB)),
    ]);
}

/// A line dense with user informations costs as a plain line does (D-29(5)): one every 14 bytes, behind an escape and
/// a percent-escape, so every reading finds one there (before, each reading's list of them was held: 186 MB at the
/// peak of one mask, 33 MB plain).
#[test]
fn one_mask_of_a_line_dense_with_user_informations_costs_as_a_plain_line_does() {
    bounded(&[(
        "10 MB of `a://b:c@\\t%41 `",
        "a://b:c@\\t%41 ".repeat(10 * (1 << 20) / 14),
    )]);
}

/// A line dense with keys costs as a plain line does (D-29(5)): an AWS key id every 26 bytes, behind an escape and a
/// percent-escape (102 MB at the peak of one mask before, 33 MB plain).
#[test]
fn one_mask_of_a_line_dense_with_keys_costs_as_a_plain_line_does() {
    bounded(&[(
        "10 MB of `AKIA…\\t%41 `",
        "AKIAAAAAAAAAAAAAAAAA\\t%41 ".repeat(10 * (1 << 20) / 26),
    )]);
}

/// A line of joiners costs as a plain line does (D-35(2)): a key of a fixed format may start after each, and one that
/// starts and is no key is read a bounded number of bytes.
#[test]
fn one_mask_of_a_line_of_joiners_costs_as_a_plain_line_does() {
    const MB: usize = 1 << 20;
    bounded(&[
        ("3 MB of `-_`", "-_".repeat(3 * MB / 2)),
        ("3 MB of `github_pat_`", "github_pat_".repeat(3 * MB / 11)),
        (
            "3 MB of `a-AKIA…_`",
            "a-AKIAAAAAAAAAAAAAAAAA_".repeat(3 * MB / 23),
        ),
    ]);
}

/// A map's keys that the mask writes alike are numbered in time linear in their count (D-33(6)): twice the keys cost no
/// more than a fixed factor (before, each key's search started again at `(2)`: 8,000 keys took 22 s, 16,000 took 90 s).
#[test]
fn keys_the_mask_writes_alike_are_numbered_in_linear_time() {
    let alike = |count: usize| -> std::collections::BTreeMap<String, usize> {
        (0..count)
            .map(|n| (format!("ghp_{n:06}u8jzPde0IgxLd6GncfBAepfJBd0Kh8"), n))
            .collect()
    };
    let cost = |count: usize| {
        let map = alike(count);
        (0..3)
            .map(|_| {
                let started = spent();
                let text = Reader::Model.json(&map).expect("a map is JSON");
                assert!(text.contains(&format!("\"‹masked› ({count})\"")));
                spent() - started
            })
            .min()
            .expect("three runs")
    };
    let (half, whole) = (cost(16_000), cost(32_000));
    let bound = (half * 4).max(Duration::from_millis(250));
    assert!(whole <= bound, "16,000 keys {half:?}, 32,000 {whole:?}");
}

/// A JSON text another program answered is read in memory within a factor of its length, whatever it is made of
/// (D-34(13)): before, an object of one member took a map's node of eleven (`{"a":1},` at 10 MB held 88 times that).
/// Its shape decides the factor: what a value of one byte takes, its share of a list that doubles, and a number's text.
#[test]
fn a_json_text_is_read_in_memory_within_a_factor_of_its_length() {
    let mut readings = Vec::new();
    for (item, most) in [
        ("{\"a\":1}", 16),
        ("[1]", 26),
        ("1", 34),
        ("{}", 17),
        ("\"\"", 17),
        ("{\"a\":{\"b\":{\"c\":true}}}", 10),
        ("{\"aaaaaaaa\":\"bbbbbbbb\",\"c\":null}", 6),
    ] {
        let text = format!(
            "[{item}{}]",
            format!(",{item}").repeat((4 << 20) / (item.len() + 1))
        );
        let before = HELD.with(Cell::get);
        PEAK.with(|peak| peak.set(before));
        let read = specforge_common::written_json::Json::read(&text);
        // Judging it makes no copy of it (`written_violations`).
        let judged = read.as_ref().map(|read| {
            let schema = serde_json::json!({"type": "array", "items": {"type": ["object", "array", "number", "string"]}});
            specforge_common::shape::written_violations(&schema, read)
        });
        let peak = usize::try_from(PEAK.with(Cell::get) - before).expect("a peak is no less");
        assert_eq!(judged, Some(Vec::new()));
        readings.push(format!("{item}: {} bytes, {peak} held", text.len()));
        assert!(peak <= most * text.len(), "{readings:#?}");
    }
    eprintln!("{readings:#?}");
}

/// Each of `lines` (a name and the line) costs time within a fixed factor of a plain line of its length, and memory
/// within two texts and two bits a byte.
fn bounded(lines: &[(&str, String)]) {
    const MB: usize = 1 << 20;
    let mut readings = Vec::new();
    for (name, line) in lines {
        let plain = "a".repeat(line.len());
        let (plain_time, plain_held, _) = masked(&plain);
        let (time, held, written) = masked(line);
        readings.push(format!(
            "{name}: {} bytes, {time:?} and {held} bytes held, {written} written (plain {plain_time:?}, {plain_held})",
            line.len()
        ));
        // Linear: within a fixed factor of a plain line's time (a quadratic reading of 1,000,000 `\u{` is thousands
        // of times slower), with a floor for a plain line too fast to time.
        let bound = (plain_time * 60).max(Duration::from_millis(250));
        assert!(time <= bound, "{readings:#?}");
        // At most two texts of the input's length at once (the decoded text and its reading), or of the output's when
        // it is longer (a mask longer than the credential it replaces), and two bits a byte of each of the three texts
        // for what was found in it, however many credentials the line holds.
        assert!(
            held <= 2 * line.len().max(written) + 3 * line.len() / 4 + MB,
            "{readings:#?}"
        );
    }
    eprintln!("{readings:#?}");
}
