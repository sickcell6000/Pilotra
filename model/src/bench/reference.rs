//! Optional, test-only external EXI oracle. No C code is linked into any simulator.
//! Linux x86-64 only, pinned EVerest libcbv2g. See the workspace NORMAL.md.
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("External oracle sizes are only verified on Linux x86-64");
use super::{scheduled_pair, Scenario, Schedule, Standard};
use anyhow::{ensure, Result};
use std::cell::Cell;
use std::ffi::{c_int, c_void};

type Codec = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
type Callback = unsafe extern "C" fn(c_int, c_int, c_int, c_int);
#[link(name = "refcbv2g", kind = "static")]
unsafe extern "C" {
    fn exi_bitstream_init(
        stream: *mut c_void,
        ptr: *mut u8,
        size: usize,
        offset: usize,
        cb: Option<Callback>,
    );
    fn exi_bitstream_get_length(stream: *const c_void) -> usize;
    fn decode_din_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
    fn encode_din_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
    fn decode_iso2_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
    fn encode_iso2_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
    fn decode_appHand_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
    fn encode_appHand_exiDocument(stream: *mut c_void, doc: *mut c_void) -> c_int;
}
thread_local! {static COUNT:Cell<usize>=const{Cell::new(0)};}
pub(super) fn compare(standard: Standard, sap: bool, body: &[u8]) -> Result<()> {
    let (decode, encode): (Codec, Codec) = if sap {
        (decode_appHand_exiDocument, encode_appHand_exiDocument)
    } else if standard == Standard::Din {
        (decode_din_exiDocument, encode_din_exiDocument)
    } else {
        (decode_iso2_exiDocument, encode_iso2_exiDocument)
    };
    // The documented verification command first checks sizes and alignment with the
    // library headers. This oracle only sees trusted, locally generated test documents.
    let mut doc = vec![0u64; 4096];
    let mut stream = [0u64; 16];
    let mut input = body.to_vec();
    let mut output = vec![0u8; 16384];
    let p = stream.as_mut_ptr().cast::<c_void>();
    let d = doc.as_mut_ptr().cast::<c_void>();
    // SAFETY: Buffers are disjoint and live across both calls. The C decoder owns no memory
    // beyond them. Its document is re-encoded with the same schema before the buffers drop.
    unsafe {
        exi_bitstream_init(p, input.as_mut_ptr(), input.len(), 0, None);
        let code = decode(p, d);
        ensure!(
            code == 0,
            "external decoder rejected {standard:?} (SAP={sap}), status {code}"
        );
        ensure!(
            exi_bitstream_get_length(p) == body.len(),
            "EXI document not fully consumed"
        );
        exi_bitstream_init(p, output.as_mut_ptr(), output.len(), 0, None);
        let code = encode(p, d);
        ensure!(code == 0, "external encoder returned {code}");
        let size = exi_bitstream_get_length(p);
        ensure!(
            output.get(..size) == Some(body),
            "external round trip differs for {standard:?} ({size} vs {} bytes)",
            body.len()
        );
    }
    COUNT.with(|v| v.set(v.get() + 1));
    Ok(())
}
pub(super) fn verify_count(expected: usize, sessions: usize) {
    let verified = COUNT.with(Cell::get);
    assert_eq!(verified, expected);
    println!("Total {verified} EXI documents across {sessions} survey sessions, including repeats");
}
#[test]
fn verify_source_compatibility() {
    COUNT.with(|v| v.set(0));
    let runs = super::compatible_pairs().unwrap();
    let verified = COUNT.with(Cell::get);
    for row in &runs {
        println!(
            "PAIR,{},{:?},{}",
            row.standard.slug(),
            row.run.example,
            row.documents
        );
    }
    assert_eq!(verified, runs.iter().map(|r| r.documents).sum::<usize>());
    assert_eq!(verified, 3720);
    println!(
        "Total {verified} compatibility EXI documents across {} runs",
        runs.len()
    );
}

#[test]
fn verify_all_exi_documents() {
    let mut total = 0usize;
    let mut sessions = 0;
    for schedule in Schedule::ALL {
        let mut subtotal = 0;
        for standard in Standard::ALL {
            for scenario in Scenario::all() {
                COUNT.with(|v| v.set(0));
                let r = scheduled_pair(standard, scenario, schedule)
                    .unwrap_or_else(|e| panic!("{standard:?} {scenario:?} {schedule:?} {e:#}"));
                let count = COUNT.with(Cell::get);
                assert_eq!(count, r.v2g_frames);
                println!(
                    "EXI,{schedule:?},{},{},{count}",
                    standard.slug(),
                    scenario.slug()
                );
                subtotal += count;
                sessions += 1;
            }
        }
        println!("Verified {schedule:?}: {subtotal} documents");
        total += subtotal;
    }
    println!(
        "Total {total} EXI documents across {sessions} runs of the two profiles, including repeats"
    );
    assert_eq!(
        sessions,
        Standard::ALL.len() * Schedule::ALL.len() * Scenario::all().count()
    );
}
