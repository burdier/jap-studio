"""Exercise Jap's embedded updater on Windows without touching any installation."""
from contextlib import contextmanager
from pathlib import Path
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

WORKER = Path("src/ui/updates/windows.ps1").read_text(encoding="utf-8")
SHELL = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
PACKAGE = "JapStudio-Windows-x64"
EXE = "jap-studio.exe"
FILES = ["README.md", "LICENSE", "assets/scripts/demo.lua", "assets/themes/default.profile"]


@contextmanager
def rehearsal(base, kind, extra=None, bundle=None):
    with tempfile.TemporaryDirectory(dir=base, prefix="Jap 'prueba' [音] & ") as scratch:
        parent = Path(scratch)
        root, stage = parent / "Jap Studio", parent / ".jap-backup-0.0.1-test"
        stage.mkdir()
        for name in FILES:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("old")
        (root / EXE).write_bytes((base / "fixture.exe").read_bytes())
        archive = stage / "package.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            if kind == "wrong-image":
                z.writestr(PACKAGE + "/" + EXE, "not an executable")
            else:
                z.write(base / "fixture.exe", PACKAGE + "/" + EXE)
            for name in FILES:
                z.writestr(PACKAGE + "/" + name, kind)
            if extra:
                z.writestr(extra, "unexpected")
        if bundle is not None:
            shutil.copyfile(bundle, archive)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        if kind == "corrupt":
            archive.write_bytes(archive.read_bytes()[:-1])
        owner = subprocess.Popen([str(root / EXE), "owner"], stdin=subprocess.PIPE)
        helper = None
        try:
            assert owner.poll() is None
            helper = subprocess.Popen(
                [str(SHELL), "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", WORKER],
                cwd=parent, env=dict(os.environ, JAP_ROOT=str(root), JAP_STAGE=str(stage),
                                     JAP_OWNER=str(owner.pid), JAP_SHA256=digest),
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            yield owner, helper, root, stage
        finally:
            for p in (owner, helper):
                if p is not None and p.poll() is None:
                    p.stdin.close()
                    p.wait(timeout=15)


def check_bundle(base, bundle):
    assert 0 < bundle.stat().st_size <= 256 * 1024 * 1024
    with rehearsal(base, "bundle", bundle=bundle) as (owner, helper, root, stage):
        assert helper.stdout.readline().strip() == "READY"
        with zipfile.ZipFile(bundle) as z:
            for info in z.infolist():
                if not info.is_dir():
                    file = stage / info.filename.replace(chr(92), "/")
                    assert file.read_bytes() == z.read(info), info.filename
        assert (stage / PACKAGE / EXE).read_bytes() == Path("target/release/daw-gpui.exe").read_bytes()
        helper.stdin.close()
        assert helper.wait(timeout=10) == 0 and owner.poll() is None
        assert (root / "LICENSE").read_text() == "old"
        print("Validated and cancelled the full Windows ZIP", hashlib.sha256(bundle.read_bytes()).hexdigest())


def run(base):
    # A real running image holds the old exe. The replacement records what it
    # read from the installed assets. A nonzero early exit must restore both.
    fixture = base / "fixture.rs"
    fixture.write_text('''
fn main() {
    if std::env::args().nth(1).as_deref() == Some("owner") {
        let _ = std::io::stdin().read_line(&mut String::new());
        return;
    }
    let tag = std::fs::read_to_string("LICENSE").unwrap();
    assert!(std::env::var_os("JAP_UPDATE_START").is_some());
    let restored = std::env::var_os("JAP_UPDATE_RESTORED").is_some();
    assert_eq!(restored, tag == "old");
    std::fs::write(format!("../started-{tag}"), "ok").unwrap();
    if tag == "crash" { std::process::exit(42); }
}
''')
    subprocess.run(["rustc", "--edition", "2024", str(fixture), "-o", str(base / "fixture.exe")], check=True)
    if len(sys.argv) == 2:
        check_bundle(base, Path(sys.argv[1]))
        return
    for kind, extra in [("corrupt", None), ("wrong-image", None), ("escape", PACKAGE + "/../../outside"),
                        ("duplicate", PACKAGE + "/license"), ("device", PACKAGE + "/assets/NUL.bin"),
                        ("alternate", PACKAGE + "/assets/file:stream"), ("unrelated", "unrelated/test")]:
        with rehearsal(base, kind, extra) as (owner, helper, root, stage):
            assert helper.stdout.readline().strip() == "INVALID", kind
            assert helper.wait(timeout=10) != 0
            assert (root / "LICENSE").read_text() == "old" and owner.poll() is None
            assert not (stage.parent / "outside").exists()
            print("rejected", kind, flush=True)
    for kind in ("cancel", "new", "crash", "tamper", "custom"):
        with rehearsal(base, kind) as (owner, helper, root, stage):
            assert helper.stdout.readline().strip() == "READY", kind
            if kind == "cancel":
                helper.stdin.close()
                assert helper.wait(timeout=10) == 0
                assert not (stage / "previous").exists() and owner.poll() is None
                assert (root / "LICENSE").read_text() == "old"
                print("cancel preserved original", flush=True)
                continue
            if kind == "tamper":
                (stage / PACKAGE / "assets/scripts/demo.lua").write_text("replaced")
            if kind == "custom":
                (root / "session.loro").write_text("music")
            helper.stdin.write("APPLY\n")
            helper.stdin.close()
            try:
                helper.wait(timeout=0.5)
                raise AssertionError("worker did not wait for owner")
            except subprocess.TimeoutExpired:
                assert (root / "LICENSE").read_text() == "old"
            owner.stdin.close()
            owner.wait(timeout=10)
            assert helper.wait(timeout=30) == (0 if kind == "new" else 1), kind
            expected = "new" if kind == "new" else "old"
            assert all((root / p).read_text() == expected for p in FILES)
            signal = stage.parent / ("started-" + expected)
            for _ in range(100):
                if signal.is_file():
                    break
                time.sleep(0.05)
            assert signal.is_file(), kind
            if kind == "new":
                assert (stage / "previous/LICENSE").read_text() == "old"
            if kind == "custom":
                assert (root / "session.loro").read_text() == "music"
            if kind == "crash":
                assert (stage / "failed/LICENSE").read_text() == "crash"
            if kind == "tamper":
                assert not (stage.parent / "started-tamper").exists()
            print(kind, "->", expected, flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp))
