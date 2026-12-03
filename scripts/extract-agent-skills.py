#!/usr/bin/env python3
"""Extract an agent-usage v1 stream from stdin into a destination directory."""
import argparse
import pathlib
import re
import sys


def read_header(stream):
    header = bytearray()
    for _ in range(100):
        byte = stream.read(1)
        if byte == b"\r":
            if stream.peek(1).startswith(b"\n"):
                stream.read(1)
            return bytes(header)
        if byte == b"\n":
            return bytes(header)
        if not byte:
            break
        header.extend(byte)
    raise ValueError("unterminated or oversized header")


def read_exact(stream, size):
    data = stream.read(size)
    if len(data) != size:
        raise ValueError("truncated stream")
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=pathlib.Path)
    args = parser.parse_args()
    stream = sys.stdin.buffer
    if read_header(stream) != b"AGENT-USAGE/1":
        raise ValueError("invalid stream header")
    files = {}
    while True:
        header = read_header(stream)
        if not re.fullmatch(rb"(0|[1-9][0-9]*) (0|[1-9][0-9]*)", header):
            raise ValueError("invalid record header")
        path_size, data_size = map(int, header.split())
        if path_size == 0 and data_size == 0:
            if stream.read(1):
                raise ValueError("trailing data")
            break
        if not 0 < path_size <= 4096 or data_size > 16 * 1024 * 1024:
            raise ValueError("record size out of range")
        path = read_exact(stream, path_size).decode("utf-8")
        parts = path.split("/")
        skill = parts[0]
        if len(parts) < 2 or len(skill) > 64 or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", skill):
            raise ValueError("invalid skill directory")
        if any(not re.fullmatch(r"[a-zA-Z0-9_.-]+", p) or p in (".", "..") for p in parts[1:]):
            raise ValueError("unsafe path")
        if path in files:
            raise ValueError("duplicate path")
        files[path] = read_exact(stream, data_size)
    root = args.destination
    root.mkdir(parents=True, exist_ok=True)
    for path in files:
        target = root.joinpath(*path.split("/"))
        if target.exists() or target.is_symlink():
            raise ValueError(f"destination already exists: {target}")
        for parent in target.parents:
            if parent == root.parent:
                break
            if parent.is_symlink() or (parent.exists() and not parent.is_dir()):
                raise ValueError(f"invalid destination directory: {parent}")
            if parent != root and parent.relative_to(root).as_posix() in files:
                raise ValueError(f"file used as a directory: {parent}")
    for path, data in files.items():
        target = root.joinpath(*path.split("/"))
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as output:
            output.write(data)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, UnicodeError) as error:
        print(f"extract-agent-skills: {error}", file=sys.stderr)
        sys.exit(1)
