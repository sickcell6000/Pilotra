//! Standalone, optional offline test driver. Never included in bench or in the web page.
//! Usage on Linux x86-64, from the B1 model directory: check-reference PATH_TO_LIBCBV2G
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const REV: &str = "e837e14d24683f47dca77ac292cdb98d9436de36";
const ABI: &str = r#"
#include <cbv2g/common/exi_bitstream.h>
#include <cbv2g/app_handshake/appHand_Datatypes.h>
#include <cbv2g/din/din_msgDefDatatypes.h>
#include <cbv2g/iso_2/iso2_msgDefDatatypes.h>
#define CHECK(type,sz,al) _Static_assert(sizeof(type)==(sz) && _Alignof(type)==(al), "unexpected layout for " #type)
CHECK(exi_bitstream_t,56,8);
CHECK(struct appHand_exiDocument,588,4);
CHECK(struct din_exiDocument,10976,8);
CHECK(struct iso2_exiDocument,24184,8);
"#;
fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("{cmd:?}: {status}").into());
    }
    Ok(())
}
fn git(root: &Path, args: &[&str]) -> Result<String> {
    let result = Command::new("git").current_dir(root).args(args).output()?;
    if !result.status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(String::from_utf8(result.stdout)?.trim().to_string())
}
fn main() -> Result<()> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("only tested on x86-64 Linux".into());
    }
    if !Path::new("src/bench/reference.rs").is_file() {
        return Err("run from pilot-b1/model".into());
    }
    let src = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("expected the libcbv2g checkout path")?,
    )
    .canonicalize()?;
    if git(&src, &["rev-parse", "HEAD"])? != REV
        || !git(&src, &["status", "--porcelain", "--", "include", "lib"])?.is_empty()
    {
        return Err(format!("expected a clean libcbv2g checkout at {REV}").into());
    }
    let compiler = env::var_os("CC").unwrap_or_else(|| "cc".into());
    let mut abi = Command::new(&compiler)
        .arg("-I")
        .arg(src.join("include"))
        .args(["-std=c11", "-fsyntax-only", "-x", "c", "-"])
        .stdin(Stdio::piped())
        .spawn()?;
    abi.stdin.take().unwrap().write_all(ABI.as_bytes())?;
    if !abi.wait()?.success() {
        return Err("reference ABI mismatch".into());
    }
    println!("libcbv2g {REV}: all four size and alignment checks passed.");
    let cache =
        env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from);
    let out = cache.join("pilot-reference").join(REV);
    fs::create_dir_all(&out)?;
    let out = out.canonicalize()?;
    let mut objects = vec![];
    for dir in ["common", "app_handshake", "din", "iso_2"] {
        let sources = git(&src, &["ls-files", &format!("lib/cbv2g/{dir}/*.c")])?;
        for (n, file) in sources.lines().enumerate() {
            let obj = out.join(format!("{dir}-{n}.o"));
            run(Command::new(&compiler)
                .arg("-I")
                .arg(src.join("include"))
                .args(["-O1", "-c"])
                .arg(src.join(file))
                .arg("-o")
                .arg(&obj))?;
            objects.push(obj);
        }
    }
    if objects.len() != 15 {
        return Err("missing reference sources".into());
    }
    let ar = env::var_os("AR").unwrap_or_else(|| "ar".into());
    run(Command::new(ar)
        .arg("rcs")
        .arg(out.join("librefcbv2g.a"))
        .args(&objects))?;
    let flags = format!(
        "--cfg\x1fpilot_reference\x1f-L\x1fnative={}",
        out.to_str().ok_or("expected a UTF-8 output path")?
    );
    let test = |filter: &str, extra: &[&str]| {
        run(Command::new("cargo")
            .env("CARGO_ENCODED_RUSTFLAGS", &flags)
            .args([
                "test",
                "-p",
                "pilot-b1-model",
                "--locked",
                "--offline",
                "--release",
                "--lib",
                "--target",
                "x86_64-unknown-linux-musl",
                filter,
                "--",
                "--nocapture",
            ])
            .args(extra))
    };
    test("bench::reference::verify_source_compatibility", &[])?;
    test("bench::session::compat::regressions::varied_delivery_times_match_the_independent_projection", &[])?;
    test(
        "bench::session::compat::readings::variation_preserves_decisions_and_virtual_energy",
        &[],
    )?;
    test("bench::reference::verify_all_exi_documents", &[])?;
    test(
        "bench::tests::equipment_matrix_both_profiles",
        &["--ignored"],
    )?;
    test("bench::normal_tests::presence_and_pilot_cross_product", &[])?;
    test("bench::tests::half_mwh_rounds_up_once_at_readout", &[])
}
