//! 저장소 `bin/engram-install` 을 가짜 `ENGRAM_HOME` 과 임시 서명(`-`)으로 돌린다.
//! 배포마다 실행 파일 경로와 서명 식별자가 같아야 macOS 가 폴더 접근 허락을 다시 묻지 않는다.

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-install");

fn release(root: &Path, name: &str) -> PathBuf {
    let dir = root.join("releases").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_engram-export"), dir.join("engram-export")).unwrap();
    fs::write(dir.join("mlx.metallib"), name).unwrap();
    dir
}

fn install(root: &Path, dir: &Path) {
    let out = Command::new(SCRIPT).arg(dir).env("ENGRAM_HOME", root).env("ENGRAM_SIGN_IDENTITY", "-").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn signed_as(bin: &Path) -> String {
    let out = Command::new("codesign").arg("-dv").arg(bin).output().unwrap();
    String::from_utf8_lossy(&out.stderr).lines().find_map(|l| l.strip_prefix("Identifier=")).unwrap_or("").to_owned()
}

fn read(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap().trim().to_owned()
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(codesign)")]
fn install_keeps_one_path_and_one_identity() {
    let tmp = Tmp::new("install-test");
    let root = tmp.path();
    let cur = root.join("current");
    let old = release(root, "aaa");
    symlink(&old, &cur).unwrap();

    let b = release(root, "bbb");
    install(root, &b);
    assert!(!fs::symlink_metadata(&cur).unwrap().file_type().is_symlink(), "바로가기였던 current 가 진짜 폴더가 된다");
    assert_eq!(read(cur.join("RELEASE")), "bbb");
    assert_eq!(read(cur.join("mlx.metallib")), "bbb");
    assert_eq!(signed_as(&cur.join("engram-export")), "engram-export", "식별자는 빌드와 상관없이 파일 이름");
    assert_ne!(signed_as(&b.join("engram-export")), "engram-export", "릴리스 보관본은 그대로 둔다");
    assert_eq!(read(old.join("mlx.metallib")), "aaa", "옛 바로가기가 가리키던 릴리스도 그대로");

    let dir = fs::metadata(&cur).unwrap().ino();
    install(root, &release(root, "ccc"));
    assert_eq!(fs::metadata(&cur).unwrap().ino(), dir, "두 번째부터는 같은 폴더 안의 파일만 바꾼다");
    assert_eq!(read(cur.join("RELEASE")), "ccc");
    assert_eq!(read(cur.join("mlx.metallib")), "ccc");
    assert_eq!(signed_as(&cur.join("engram-export")), "engram-export");
    assert!(!root.join(".current.new").exists(), "작업 폴더를 남기지 않는다");
}
