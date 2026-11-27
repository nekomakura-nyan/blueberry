# Build and flash

## Prerequisites (already installed on this machine)

| Tool | Version | Notes |
|---|---|---|
| Rust | 1.98.1 (host) | `rustup` |
| Xtensa Rust | 1.98.1.0 (`esp` toolchain) | `espup install -k -v 1.98.1.0 -s -t esp32s3` |
| `espup` | 0.19.0 | `cargo install espup --locked` |
| `cargo-espflash` | 4.7.0 | `cargo install cargo-espflash --locked` |
| `ldproxy` | 0.3.5 | `cargo install ldproxy --locked` (required by the linker) |
| CMake | 4.4.5 | `py -3.14 -m pip install --user cmake` |
| Ninja | 1.13.2 | `py -3.14 -m pip install --user ninja` |
| ESP-IDF | v5.5 | cloned by `esp-idf-sys` to `%USERPROFILE%\.espressif\esp-idf\v5.5` |
| Python | 3.14.7 | try it first; 3.12 is the fallback |

`esp-idf-sys` also needs `ldproxy` on `PATH` (installed to `%USERPROFILE%\.cargo\bin`).

## Environment

`scripts/build.ps1` and `scripts/flash.ps1` set these automatically:

```powershell
$env:RUSTUP_TOOLCHAIN = "esp"
$env:LIBCLANG_PATH = "$env:USERPROFILE\.rustup\toolchains\esp\xtensa-esp32-elf-clang\esp-clang\bin\libclang.dll"
$env:PATH = "C:\Users\<you>\.cargo\bin;$env:USERPROFILE\.rustup\toolchains\esp\xtensa-esp32-elf-clang\esp-clang\bin;C:\Users\<you>\AppData\Local\Python\bin;C:\Users\<you>\AppData\Roaming\Python\Python314\Scripts;C:\Users\<you>\AppData\Local\Python\pythoncore-3.14-64\Scripts;$env:PATH"
$env:CARGO_TARGET_DIR = "C:\t"
$env:IDF_PATH = "$env:USERPROFILE\.espressif\esp-idf\v5.5"
```

`CARGO_TARGET_DIR=C:\t` is required: `esp-idf-sys` rejects output paths
longer than 88 characters on Windows.

## Build

```powershell
cd firmware/blueberry-os
.\scripts\build.cmd
```

or directly:

```powershell
Set-Location firmware
cargo build --release
```

The binary is written under `C:\t\xtensa-esp32s3-espidf\release\`.

## Flash

The XIAO ESP32-S3 is currently detected on **COM6** as
`VID_303A:PID_1001` (USB JTAG/serial debug unit).

```powershell
.\scripts\flash.cmd COM6
```

Equivalent:

```powershell
cargo espflash flash --release --monitor --partition-table partitions.csv --port COM6
```

Read the console after a physical reset:

```powershell
.\scripts\monitor.cmd COM6 10
```

## Troubleshooting

| Symptom | Fix |
|---|---|
| `Too long output directory` | Set `CARGO_TARGET_DIR=C:\t` (the scripts do this). `subst` does not work. |
| `cargo metadata ... could not find Cargo.toml` | Keep `CARGO_WORKSPACE_DIR = { value = "", relative = true }` in `firmware/.cargo/config.toml`. |
| `linker 'ldproxy' not found` | `cargo install ldproxy --locked` and ensure `%USERPROFILE%\.cargo\bin` is on `PATH`. |
| `undefined reference to __embassy_time_queue_item_from_waker` | Keep `embassy-time = { version = "0.5", features = ["generic-queue-8"] }` in `firmware/Cargo.toml`. |
| Windows Git `fork`/`dofork` error while cloning ESP-IDF submodules | Run `scripts/fix-idf-submodules.cmd` (uses WSL's Linux git). |
| ESP-IDF rejects Python 3.14 | Install Python 3.12 (`winget install --id Python.Python.3.12 -e`), put it first on `PATH`, delete `%USERPROFILE%\.espressif\python_env`, rebuild. |
| ROM log says `boot:0x23 (DOWNLOAD(USB/UART0))`, `waiting for download` | Release the BOOT button (GPIO0) and press RESET / power-cycle. `espflash`/`esptool` USB resets always enter download mode. If it persists, remove the Round Display: it can press the XIAO's BOOT button. |
| No COM port after enabling USB OTG (P4) | ESP32-S3 shares the USB PHY between OTG and USB-Serial-JTAG. Hold BOOT and reset to enter the ROM loader, or keep USB-Serial-JTAG for the console. |
