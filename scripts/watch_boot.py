"""Reconnecting ESP32-S3 console watcher.

Unlike read_serial.py, this keeps retrying when the port disappears during a
USB replug, so boot logs are not lost.

Usage:
    py scripts/watch_boot.py COM6 180
    scripts/watch_boot.cmd COM6 180
"""

import sys
import time

import serial


def main() -> int:
    port = sys.argv[1] if len(sys.argv) > 1 else "COM6"
    seconds = float(sys.argv[2]) if len(sys.argv) > 2 else 60.0

    end = time.time() + seconds
    handle = None
    while time.time() < end:
        if handle is None:
            try:
                handle = serial.Serial(port, 115200, timeout=0.5)
                print(f"[watch] opened {port}", file=sys.stderr, flush=True)
            except Exception:  # noqa: BLE001
                time.sleep(0.5)
                continue

        try:
            data = handle.read(4096)
            if data:
                sys.stdout.buffer.write(data)
                sys.stdout.buffer.flush()
        except Exception as exc:  # noqa: BLE001
            print(f"[watch] disconnected: {exc}", file=sys.stderr, flush=True)
            try:
                handle.close()
            except Exception:  # noqa: BLE001
                pass
            handle = None
            time.sleep(0.5)

    if handle is not None:
        handle.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
