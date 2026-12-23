#!/usr/bin/env python3
"""Install the verified stereo SCNet weights. No audio or project is read."""
import argparse
from contextlib import closing
from hashlib import sha256
import os
from pathlib import Path
import sys
from tempfile import NamedTemporaryFile
from urllib.request import urlopen

NAME = "scnet.int8.onnx"
REVISION = "af9bf78fdf676109a67211b32a3b54a1069acd40"
URL = f"https://huggingface.co/square-zero-labs/scnet/resolve/{REVISION}/{NAME}"
SIZE = 12_900_277
SHA256 = "98228931494151762a1c4ab1ec7899a894b1f81fd4a509921a9d2f9bacc50845"


def default_dir():
    if os.name == "nt":
        root = Path(os.environ["LOCALAPPDATA"])
    elif sys.platform == "darwin":
        root = Path.home() / "Library" / "Application Support"
    else:
        root = Path(os.environ.get("XDG_DATA_HOME") or ".")
        if not root.is_absolute():
            root = Path.home() / ".local" / "share"
    return root / "jap-studio" / "models"


def atomic_write(path, data):
    tmp = None
    try:
        with NamedTemporaryFile(dir=path.parent, delete=False) as stream:
            tmp = Path(stream.name)
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(tmp, path)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from-file", type=Path, help="use a previously downloaded model")
    parser.add_argument("--output-dir", type=Path, default=default_dir())
    args = parser.parse_args()
    license_text = Path(__file__).with_name("SCNet-LICENSE.txt").read_bytes()
    with closing(args.from_file.open("rb") if args.from_file else urlopen(URL, timeout=90)) as stream:
        data = stream.read(SIZE + 1)
    if len(data) != SIZE or sha256(data).hexdigest() != SHA256:
        parser.error("Wrong size or SHA-256. The installed model has not changed.")
    args.output_dir.mkdir(parents=True, exist_ok=True)
    atomic_write(args.output_dir / "SCNet-LICENSE.txt", license_text)
    path = args.output_dir / NAME
    atomic_write(path, data)
    print(f"SCNet INT8 verified and installed at {path}")


if __name__ == "__main__":
    try:
        main()
    except OSError as err:
        sys.exit(f"Could not install SCNet: {err}")
