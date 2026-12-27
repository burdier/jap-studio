#!/usr/bin/env python3
"""Exercise Jap's real output with a disposable, hardware-free PipeWire server.

Pass the path to the Rust test executable for --bin daw-gpui, built with
cargo test --release --bin daw-gpui --no-run. Requires PipeWire and WirePlumber.
"""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time


def stop(proc):
    if proc is None or proc.poll() is not None:
        return
    proc.terminate()
    try:
        proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()


def exercise(test_bin, mode):
    with tempfile.TemporaryDirectory(prefix="jap-pw-") as tmp:
        runtime = Path(tmp)
        env = dict(PATH=os.environ["PATH"], HOME=tmp, XDG_RUNTIME_DIR=tmp,
                   XDG_CONFIG_HOME=tmp, PIPEWIRE_RUNTIME_DIR=tmp,
                   PIPEWIRE_REMOTE="pipewire-0", JAP_TEST_PRIVATE_PIPEWIRE=mode)
        config = runtime / "pipewire/pipewire.conf.d"
        config.mkdir(parents=True)
        (config / "90-jap-test.conf").write_text("""
context.objects = [
    { factory = adapter args = {
        factory.name = support.null-audio-sink
        node.name = jap_test_sink
        media.class = Audio/Sink
        audio.position = [ FL FR ]
    } }
]
""")
        server = policy = test = None
        with (runtime / "server.log").open("w+") as log:
            def launch(*args):
                return subprocess.Popen(args, env=env, stdout=log, stderr=log)

            def start():
                nonlocal server, policy
                server = launch("pipewire")
                for _ in range(100):
                    if (runtime / "pipewire-0").is_socket():
                        break
                    if server.poll() is not None:
                        raise RuntimeError("private PipeWire startup failed")
                    time.sleep(.02)
                else:
                    raise TimeoutError("no private PipeWire socket")
                # The policy-only profile never registers real hardware.
                policy = launch("wireplumber", "-p", "policy")
                time.sleep(.45)
                if policy.poll() is not None:
                    raise RuntimeError("policy session startup failed")

            try:
                start()
                trace = runtime / "test.log"
                with trace.open("w") as output:
                    test = subprocess.Popen(
                        [test_bin, "recover_shared_output_after_server_restart",
                         "--ignored", "--nocapture"], env=env, stdout=output, stderr=output)
                deadline = time.monotonic() + 28
                disconnected = restarted = False
                while test.poll() is None:
                    if time.monotonic() >= deadline:
                        raise TimeoutError(f"{mode} test hung")
                    text = trace.read_text()
                    if not disconnected and "JAP_TEST_DISCONNECT" in text:
                        stop(server)
                        stop(policy)
                        disconnected = True
                    if "JAP_TEST_PAUSED" in text and not restarted and mode in ("recover", "cancel"):
                        time.sleep(.6)
                        start()
                        restarted = True
                    time.sleep(.015)
                text = trace.read_text()
                if not disconnected or test.returncode or "1 passed" not in text:
                    raise RuntimeError(f"{mode} failed")
                print(mode, *(line for line in text.splitlines() if line.startswith(("JAP_", "terminal"))),
                      "PASS", sep="\n", flush=True)
            except Exception:
                log.seek(0)
                print(log.read()[-2500:], file=sys.stderr)
                if (runtime / "test.log").exists():
                    print((runtime / "test.log").read_text()[-2000:], file=sys.stderr)
                raise
            finally:
                stop(test)
                stop(policy)
                stop(server)


if __name__ == "__main__":
    for case in sys.argv[2:] or ("recover", "cancel", "record", "timeout"):
        exercise(Path(sys.argv[1]).resolve(strict=True), case)
