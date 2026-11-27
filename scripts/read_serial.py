"""Read the ESP32-S3 USB Serial/JTAG console for a few seconds.

Usage:
    py scripts/read_serial.py COM6 10
    scripts/monitor.cmd COM6 10
"""

import sys
import time

import serial


def main() -> int:
    port = sys.argv[1] if len(sys.argv) > 1 else "COM6"
    seconds = float(sys.argv[2]) if len(sys.argv) > 2 else 10.0

    try:
        ser = serial.Serial(port, 115200, timeout=0.5)
    except Exception as exc:  # noqa: BLE001
        print(f"open failed: {exc}", file=sys.stderr)
        return 1

    end = time.time() + seconds
    try:
        while time.time() < end:
            data = ser.read(4096)
            if data:
                sys.stdout.buffer.write(data)
                sys.stdout.buffer.flush()
    finally:
        ser.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
