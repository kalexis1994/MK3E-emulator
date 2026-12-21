# Diagnosing application entry

Two different questions matter. Did the keyboard enumerate a particular USB interface? If the processor enters the application, which display or USB activity follows? Only the first question can be measured with the Windows monitor. The ARM lab starts at the reset vector, after any loader decision.

## Physical observation without a firmware transfer

For an owner-coordinated session, begin with a single KeyLab Essential 61 mk3 in normal mode, no live session and no update in progress. Run `python tools/watch_keylab_boot.py --seconds 300` from the repository root. It prints its new directory under `out/boot-*`. Wait for the initial verified normal event before any power cycle. A file named `stop` inside that session directory ends it early. The timeout is limited to ten minutes. No other software needs to be opened.

[The monitor](../tools/watch_keylab_boot.py) binds to the original Windows hub and port. Its only repeated query is [connection information](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ns-usbioctl-_usb_node_connection_information_ex). It requests standard descriptors to verify a recognized device, rechecking its address. It never opens a MIDI or DFU device, submits firmware data, or requests a serial string. The log omits addresses, serial numbers, raw descriptors and port paths.

- A transition is a candidate from the 18-byte device descriptor. Only a subsequent **verified** event counts as a profile match.
- The stock and MCU Flash profiles use identical vendor and product IDs. Full configuration lengths are 215 and 27 bytes respectively. Update mode also requires the MCU Flash interface name.
- The lab profile requires all 124 configuration bytes, the expected manufacturer, product and an allowed configuration name. Its shared test ID alone is insufficient. A match would establish that the device returned these descriptors, without identifying a particular binary.
- The monitor sleeps 20 ms between samples. USB enumeration, scheduling and Windows caching introduce gaps. Inspect the largest observed gap, unavailable samples and verification errors. A transition to unavailable means the query could not be trusted. Never infer the exact power-off time, time in reset, or absence of a brief application from this trace.
- UCX is a separate Windows tracing method. USBPcap was used on the earlier machine for the actual DFU status exchanges. A descriptor monitor cannot recover the same packet history.

Use `python -m unittest -q tools.test_watch_keylab_boot` for synthetic tests. Never retry the failed 0.0.1 or 0.0.2 archives as a monitor calibration.

### Second PC observation on 2026-12-20

The first normal restart showed the Arturia logo and then the program, according to the owner. The hub matched the 215-byte configuration both before and after the restart. A second session followed the owner entering update mode with contextual keys 3 and 4 at power-on using the [Arturia procedure](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update). The owner then reconnected normally and confirmed the program returned.

| Milliseconds from monitor start | Verified mode | Configuration bytes |
| ---: | --- | ---: |
| 0 | Normal | 215 |
| 29,500 | MCU Flash | 27 |
| 89,156 | Normal | 215 |

The second session sampled 5,420 times in 110.906 seconds. Two intervals around the manual power cycles produced 264 unavailable samples. The maximum sample gap was 62 ms and the monitor reported zero descriptor verification errors. The owner controlled both intervals. These numbers are observations of a Windows port, not device startup latencies. The monitor stopped after the normal configuration returned. No firmware transfer occurred.

The installed-device list and local SetupAPI installation logs had no match for the shared lab USB ID during this check. These records do not cover the other PC or every transient connection. Starting a UCX trace here returned Windows error 5. The descriptor reader ran with the existing privileges and no extra drivers. The earlier diagnostic trials remain outside the scope of this physical observation.

## ARM-only comparison

Run `./build.ps1 run --locked -- diagnose-boot --output out/diagnostics`. The report includes the SHA-256 of the raw application and checks it against the recorded payloads in [display-trials.json](../tests/fixtures/display-trials.json). A null match means a different image. The default firmware leaves D+ disabled intentionally. To compare the fixed display source profile in Unicorn, use a fresh PowerShell session and a separate output folder.

```powershell
try {
    $env:RF_BANK_DISPLAY = '1'
    .\build.ps1 run --locked --features private-usb-test -- diagnose-boot --output out/diagnostics/display
    .\build.ps1 test --locked --features private-usb-test --lib boot_diagnostics
} finally {
    Remove-Item Env:RF_BANK_DISPLAY -ErrorAction SilentlyContinue
    .\build.ps1 build --locked
}
```

No update archive is created. These commands build a local test image and operate on emulator memory. Only the files listed in the report's captures array belong to that run.

The [observer](../src/emulation/native_lcd/boot_diagnostics/observations.rs) records guest PC, interrupt mask and completed SPI transfers at the first VTOR write, SPI data byte, flash capacity read, USB core write, D+ request and idle. No timestamps are inferred. Each case runs from MSP with inactive USB and from PSP with stale USB. The stop on the factory read is a deliberate observation boundary. It simulates neither a processor fault nor real factory data.

### Results on the second Windows checkout

The standard build measured 19,260 bytes, 301 modeled blocks of at most 64 bytes, and eleven byte-exact in-memory restorations. The display-only rebuild with rustc 1.97.1 measured 12,116 bytes, SHA-256 `8f20315a9c850906bbc3eb884c47e731e9e7152a158ede0b1c2cc049a7c5e189`. Neither trial payload matched. Keep the recorded 12,052- and 12,068-byte trials separate from this experiment.

| Display-only case | SPI activity | USB result in Unicorn |
| --- | --- | --- |
| Nominal | 58 transfers through RF waiting, 82 through RF / FLASH | D+ requested with interrupts enabled, EP0 panel status 0 |
| Display clock or transmit timeout | No completed transfer | EP0 status 1 or 2 |
| Receive or busy timeout | One transfer observed on the bus, no full frame | EP0 status 3 or 4 |
| Stop on the flash size read | RF waiting already complete | USB startup has not run |
| USB clock timeout | Both frames, including USB CLOCK TIMEOUT | D+ stays off |
| Both clock timeouts | No completed transfer | D+ stays off despite execution reaching idle |

The host performs simulated enumeration and reads the panel report only after observing the pull-up enabled at idle. The monitor checks that these operations do not trigger further LCD transfers. The fixed page is intended to remain visible. An absent page and missing USB profile cannot, by themselves, distinguish a missing loader handoff from early execution with no visible output. The model does not explain a return to MCU Flash. No code here exercises the physical bootloader.

The two failed trials and official recoveries shared the same terminal status. Before considering another physical firmware experiment, seek independent evidence of reset entry and a supported recovery path. A continuous LCD recording synchronized with same-port enumeration could establish positive display activity. Missing activity alone would remain inconclusive.
