//! Disposable, offline Linux guest study. Only the two pinned test programs
//! are used. This is not a device installer, bootloader or deployment service.
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::Command,
};

const OLD: &str = "a69c0ab0c480df225a9055b22d3758621d0f61511ff15381fa3b7de267472634";
const NEW: &str = "0f95c5fc5dd2f81143430e52f18bda9e5c27a07ec05e417a264e0556366196ab";
const ORIGINAL: &str = "34b1d9e44d246a56f9d0be11ea5de051f59e6bee3c4a5a2b721b98c7641b902e";
const CURRENT: &str = "19abe7c08aebcd803c166f3a4749a4dda89b6da437d4959b7e278cdcc64f4ec6";

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn verify(file: &Path, want: &str) {
    assert!(fs::symlink_metadata(file).unwrap().is_file());
    assert_eq!(hash(&fs::read(file).unwrap()), want);
}
fn sync() {
    File::open(".").unwrap().sync_all().unwrap();
}
fn put(file: &str, bytes: &[u8], executable: bool) {
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(if executable { 0o500 } else { 0o400 })
        .open(file)
        .unwrap();
    f.write_all(bytes).unwrap();
    f.sync_all().unwrap();
    drop(f);
    sync();
}
fn marker(role: &str, seq: u8, phase: &str) -> String {
    let line = format!("test-v1 {role} {seq} {phase}");
    format!("{line} {}\n", hash(line.as_bytes()))
}
fn store(role: &str, seq: u8, phase: &str) {
    let line = marker(role, seq, phase);
    put("next-marker", line.as_bytes(), false);
    fs::rename("next-marker", "marker").unwrap();
    sync();
    expect(role, seq, phase);
}
fn expect(role: &str, seq: u8, phase: &str) {
    assert_eq!(
        fs::read_to_string("marker").unwrap(),
        marker(role, seq, phase)
    );
}
fn check_report(dir: &str, current: bool) {
    let path = Path::new(dir);
    let sum = path.join("SHA256SUMS");
    verify(&sum, if current { CURRENT } else { ORIGINAL });
    let mut checked = 0;
    for row in fs::read_to_string(&sum).unwrap().lines() {
        let (h, name) = row.split_once("  ").unwrap();
        assert!(!name.contains('/') && !name.contains(".."));
        let f = path.join(name);
        verify(&f, h);
        File::open(&f).unwrap().sync_all().unwrap();
        checked += 1;
    }
    assert_eq!(checked, if current { 3 } else { 8 });
    File::open(sum).unwrap().sync_all().unwrap();
    File::open(path).unwrap().sync_all().unwrap();
    sync();
}
fn exercise(current: bool, dir: &str) {
    let (app, exe, sum) = if current {
        ("./B", NEW, CURRENT)
    } else {
        ("./A", OLD, ORIGINAL)
    };
    verify(Path::new(app), exe);
    assert!(!Path::new(dir).exists());
    println!("STUDY RUN {app} {dir}");
    let ok = Command::new(app).arg(dir).status().unwrap();
    assert!(ok.success());
    check_report(dir, current);
    println!("STUDY CHECKED {sum}");
}
fn main() {
    let args: Vec<_> = env::args().collect();
    assert_eq!(args.len(), 3);
    let role = &args[1];
    assert!(matches!(role.as_str(), "EVCC" | "SECC"));
    assert_eq!(env::current_dir().unwrap(), Path::new("/pilot-test"));
    assert_eq!(
        fs::read_to_string("fixture").unwrap(),
        format!("offline-fs-test {role}\n")
    );
    verify(Path::new("A"), OLD);
    verify(Path::new("/candidate"), NEW);
    println!("STUDY BEGIN {role} {}", args[2]);
    match args[2].as_str() {
        "cut-copy" => {
            assert!(!Path::new("marker").exists());
            store(role, 0, "A");
            let bytes = fs::read("/candidate").unwrap();
            let half = bytes.len() / 2;
            put("half", &bytes[..half], false);
            println!("STUDY HALF {half} of {}", bytes.len());
            println!("STUDY CUT copy");
        }
        "recover" => {
            expect(role, 0, "A");
            let bytes = fs::read("/candidate").unwrap();
            let seen = fs::read("half").unwrap();
            assert_eq!(seen, &bytes[..bytes.len() / 2]);
            assert_ne!(hash(&seen), NEW);
            assert!(!Path::new("B").exists());
            println!("STUDY SELECT A incomplete-copy");
            exercise(false, "report-1");
            put("candidate-complete", &bytes, true);
            verify(Path::new("candidate-complete"), NEW);
            fs::rename("candidate-complete", "B").unwrap();
            sync();
            store(role, 1, "PendingB");
            println!("STUDY CLEAN pending");
        }
        "cut-trial" => {
            expect(role, 1, "PendingB");
            verify(Path::new("B"), NEW);
            check_report("report-1", false);
            store(role, 2, "TrialB");
            println!("STUDY CUT before-health");
        }
        "fallback" => {
            expect(role, 2, "TrialB");
            assert!(!Path::new("report-3").exists());
            store(role, 3, "A");
            println!("STUDY SELECT A no-confirmation");
            exercise(false, "report-2");
            println!("STUDY CLEAN previous");
        }
        "test-again" => {
            // A separate, explicit test request. No automatic retry.
            expect(role, 3, "A");
            check_report("report-2", false);
            verify(Path::new("B"), NEW);
            store(role, 4, "PendingB");
            store(role, 5, "TrialB");
            println!("STUDY SELECT B new-request");
            exercise(true, "report-3");
            store(role, 6, "B");
            println!("STUDY CUT after-confirmation");
        }
        "cold" => {
            expect(role, 6, "B");
            verify(Path::new("B"), NEW);
            check_report("report-3", true);
            println!("STUDY SELECT B confirmed");
            println!("STUDY READBACK {CURRENT}");
            println!("STUDY CLEAN confirmed");
        }
        _ => panic!("unknown fixture"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phases_and_roles_differ() {
        assert_ne!(marker("EVCC", 1, "PendingB"), marker("SECC", 1, "PendingB"));
        assert_ne!(marker("EVCC", 1, "PendingB"), marker("EVCC", 2, "TrialB"));
        assert_ne!(marker("EVCC", 2, "TrialB"), marker("EVCC", 2, "A"));
    }
}
