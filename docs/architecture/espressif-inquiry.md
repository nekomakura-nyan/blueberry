送信先: Espressif Technical Support / Contact form (https://www.espressif.com/en/contact-us)
件名: Documentation and assurance request for ESP32-S3 Wi-Fi/BLE controller and PHY binary libraries

Dear Espressif Support,

We are developing blueberry-os, a small application OS for the Seeed Studio XIAO ESP32-S3 with the Round Display. The firmware is built with ESP-IDF v5.5 and Rust (std). The OS layer, including the service supervisor, event bus, Berry-compatible scripting VM, custom UI, and package manager, is our own implementation. The firmware builds, flashes, and runs on hardware; we have verified boot, service startup, and a 1 Hz heartbeat/LED.

We are currently deciding whether to keep ESP-IDF/FreeRTOS for the project or move the OS to a bare-metal Rust stack. A major factor is the Wi-Fi/BLE controller and PHY binary libraries: libnet80211, libpp, libbt, and libphy. These libraries are distributed as precompiled object code under the Apache License 2.0 (object form), as indicated by components/esp_wifi/lib/README.rst, components/esp_phy/lib/README.rst, and components/bt/controller/lib_esp32c3_family/README.md. Their source code is not publicly available.

The ESP32-S3 does not provide general-purpose process-level memory isolation comparable to an application-class processor with an MMU. These components therefore run in the same privileged environment as our OS, and we cannot rely on hardware-enforced isolation to contain a compromise or malfunction. We need to document this trust boundary and the related supply-chain risk as part of our security review.

We have already consulted the ESP32-S3 Technical Reference Manual and datasheet, the ESP-IDF Wi-Fi, Bluetooth, and RF calibration documentation, phy_init_data.c and phy_init_data.h, and the ESP-IDF partition table documentation.

We would appreciate your help with the following.

1. SBOM, binary identification, and versioning

For ESP-IDF v5.5 targeting ESP32-S3, please provide, where available:

- a component and binary library inventory covering the relevant Wi-Fi, Bluetooth Controller, and PHY components;
- exact library filenames, version identifiers, and source repository or submodule references;
- Git commit hashes or other identifiers for the distributed binary builds;
- SHA-256 checksums for the relevant libraries;
- known CVE, GHSA, and Espressif Security Advisory mappings;
- release notes, binary update history, and the general update cadence.

We are particularly interested in whether individual libraries can be versioned and updated independently, or whether updates are tied to specific ESP-IDF releases.

2. Security assurance and vulnerability management

Please share any available security assurance information for these binary components:

- security review or audit reports;
- penetration-testing reports or summaries;
- known vulnerability disclosures and their remediation status;
- the process for publishing security advisories;
- how fixes are backported to supported ESP-IDF release branches;
- whether issues affecting binary-only components are tracked separately from the public ESP-IDF source.

If these documents cannot be shared externally, confirmation of their availability or absence would still help. Please also tell us the correct channel for reporting potential vulnerabilities in these components.

3. RF calibration and hardware-specific constraints

We would like additional documentation on:

- the RF calibration procedure and its execution lifecycle;
- the format, versioning, and compatibility requirements of phy_init_data;
- the relationship between PHY initialization data, eFuse data, and runtime calibration;
- ESP32-S3 constraints involving PSRAM, internal RAM, DMA, and IRAM;
- Wi-Fi/BLE coexistence behavior, scheduling limits, and performance;
- power management, including sleep, wake-up, and calibration behavior.

In particular, please clarify which parts of RF initialization and calibration depend on the binary libraries and which can be managed independently.

4. Rust integration and alternative architecture guidance

We are evaluating three options.

Option A is an ESP-IDF-based Rust OS: ESP-IDF v5.5 with FreeRTOS, a Rust std environment, and our own OS services and runtime.

Option B is a bare-metal Rust OS: no_std Rust using esp-hal and esp-wifi, with our own scheduling, memory management, and OS services, and no dependency on FreeRTOS at the OS level.

Option C is a two-chip design: a Rust-based main processor running the OS, with the Wi-Fi/BLE radio isolated on a separate module or co-processor.

Please clarify:

- the recommended integration approach for Rust-based systems on ESP32-S3;
- the current capabilities and limitations of esp-hal and esp-wifi compared with ESP-IDF;
- which Wi-Fi/BLE functions still depend on binary components in each architecture;
- any known stability, compatibility, or maintenance limitations of the no_std approach;
- how the three options compare in terms of trusted computing base, auditability, and maintenance.

Our goal is to understand whether moving away from FreeRTOS actually reduces the trusted computing base, or whether the radio binaries remain an unavoidable dependency.

5. Source availability and commercial/NDA options

We understand that the source code may not be publicly available. Please clarify whether any of the following are available:

- controller or PHY source under a commercial agreement;
- source access under an NDA;
- additional internal integration or security documentation;
- independent security assessment or source review arrangements;
- a formal technical assurance statement describing the scope and limitations of the binary components.

We are prepared to sign an NDA. Because LunaLabs is an independent, unincorporated developer group, please also advise whether an individual or a named representative can sign, and what information you need for the review. We are not asking for unconditional public disclosure; we need enough technical assurance to make an informed architecture and security decision.

6. Product security documentation

Finally, please advise how customers should document these binary dependencies in their product security documentation, including:

- recording library versions and cryptographic hashes;
- tracking known vulnerabilities and update status;
- documenting unsupported or unverified security assumptions;
- maintaining traceability between firmware releases and the binary components they contain.

If possible, we would appreciate a short technical discussion with an FAE or a security engineering contact.

Project context

Hardware: Seeed Studio XIAO ESP32-S3, 8 MB SPI flash, 8 MB OPI PSRAM, and the Round Display with GC9A01, CHSC6X, microSD, RTC, and battery.

Software: ESP-IDF v5.5, Rust 1.98.1 (std), Xtensa Rust 1.98.1.0, and our own OS layer and runtime. Wi-Fi and BLE have not yet been integrated.

Status: P0 firmware build, flash, and boot verified; 138 host-side tests passing; the next phase covers display, input, storage, and connectivity.

Architecture options under evaluation: retain ESP-IDF/FreeRTOS; build a no_std Rust OS with esp-hal and esp-wifi; or use a two-chip design that isolates the radio from the main application processor.

Project details and repository: https://repos.nekomakura.space/lunalabs/blueberry

Thank you for your time. We appreciate any information or documentation you can share, even if some materials are restricted.

Best regards,

Nekomakura
Project Blueberry, developed by the LunaLabs Developer Team
(LunaLabs is an independent, unincorporated developer group.)
