# Boot paths consistent with the USB evidence

Run both commands from this repository. The first command works with the portable fixtures if you omit `--captures out`. The second requires the original application package used by the ARM lab. Neither command accesses a device.

```powershell
./build.ps1 run --locked -- replay-update --captures out --output out/boot-evidence
./build.ps1 run --locked -- boot-timeline --output out/boot-evidence
./build.ps1 test --locked --lib update_replay
./build.ps1 test --locked --test boot_timeline
```

## One visible result can have multiple histories

The [first-instruction experiment](entry-observations.md) tests the first CPU step and checks whether a later modeled stock boot exposes reset flags.

In `update-replay.json`, each identified application-mode transition contains `timeline.candidate_paths`. The [branch model](../src/emulation/update_replay/boot_paths.rs) clones the detached peripheral after the same DFU sequence and mode request. Every candidate uses its own copy. Only after simulation does the comparison read the observed profile. The supplied clock intervals place events on the host timeline. They are common to all enumerating branches.

| Hypothetical path | Next visible result |
| --- | --- |
| Loader keeps control and exposes Update | Update |
| Application starts and control returns to the loader before normal USB | Update |
| Application reaches normal enumeration | Normal |
| Application stays halted with USB detached throughout observation | No profile |

These scenarios express possible histories at the USB boundary. They are not exhaustive. In particular an observed normal profile does not identify the binary in flash. The loader binary is unavailable. There is no modeled acceptance test for an arbitrary firmware file.

## Controls

* The [logo pair](logo-trial.md) has the same byte count, busy/idle pair count, final response and completed mode request. Those fields alone cannot determine the next profile. The actual request durations differ.
* The [RF05 record](../tests/fixtures/usb-entry-trial.json) shows normal, manual Update, Update after installation, Update on a button-free power cycle and normal after recovery. An explanation limited to the original host session fails on the second Update boot. A recurring early failure remains possible.
* The [timing comparison](../src/emulation/update_replay/profile_timing.rs) uses seven earlier post-transfer disconnect intervals. It excludes all manual power cycles. Three Update intervals span 104,452–104,497 µs and four normal intervals span 125,228–125,277 µs. The later logo attempt falls inside the Update range at 104,464 µs. The recovery at 125,185 µs is closest to normal but falls 43 µs outside that range. This retrospective association does not identify an internal operation or establish a general threshold.

## RF08 instruction budgets

In `boot-timeline.json`, inspect `rf08.capture_windows`. The [Unicorn experiment](../src/emulation/port_pulse/entry_delay/capture_windows.rs) checks the local guest against the archived payload digest. For each trial it starts a fresh CPU with flash mapped and no RAM or peripherals. It gives RF08 the entire observed interval from the first GETSTATE request through the returning Update profile, including time spent transferring the file and enumerating. This deliberately overestimates the time available if execution began after that request.

| Capture | Interval (µs) | Maximum instructions at 64 MHz and one per cycle | Countdown iterations left |
| --- | ---: | ---: | ---: |
| [First](entry-delay-trial.md) | 1,123,636 | 71,912,704 | 31,152,514 |
| [Repeat](entry-delay-activity.md) | 1,125,531 | 72,033,984 | 31,091,874 |

Both runs verify the instruction pointer, countdown register and RF08 marker register. After the four setup instructions each loop iteration consumes two instructions. The model cannot reach the later peripheral setup within either window. The calculation assumes the recorded guest was fetched, a single-issue core running at most at 64 MHz, a common boot attempt and the observed timing span. The physical chip, flash contents and reset path remain unverified. An independent application-specific observation before the return to Update would distinguish the two Update histories. More samples of the same profile alone cannot.
