# RF 07 · guest-timed USB connection marker

The [port calibration](usb-port-edges.md) measured about 100 ms from a connection change to enumeration start. RF 07 asks whether a guest can produce a recognizable sequence of shorter intervals before the host obtains a descriptor.

## Guest and observer

The [shared entry assembly](../early-entry-probe/src/reset.s) records RF07, the inherited core state and DONE in SRAM before any peripheral access. Only the RF 07 build continues from this checkpoint. It selects the main stack, masks interrupts and keeps USB in reset while preparing HSI16. It selects HSI48 for USB and polls SysTick at a modeled 1 ms per wrap. After two ticks of transceiver startup and 600 detached ticks, the [guest](../port-pulse-probe/src/signal.rs) requests five connections lasting 30, 60, 30, 30 and 60 ticks. The gaps are 250, 350, 250 and 350 ticks. The sequence ends with USB in reset and SysTick off. No USB endpoints, display, MIDI or flash driver are present.

The clock and peripheral assumptions use the [STM32G0B1 definitions](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h). Silicon, clock timing and host filtering are unverified. The [emulator](../src/emulation/port_pulse/mod.rs) initially maps only application flash and RAM. It then supplies readiness bits and modeled timer wraps. The ARM binary owns the delays and transitions. Emulation covers eight initial states and three injected failures. A stalled timer during the first pulse causes an early detach.

Run these offline checks without opening a USB device.

```powershell
.\build.ps1 run --locked -- port-pulse
python tools/port_marker.py --simulated out/port-pulse.json
.\build.ps1 test --locked --test port_pulse --test early_entry
python -m unittest tools.test_port_edges
```

The 832-byte application has SHA-256 `2d63590b5868268a820cbf80315ca64c43613bcd876f2299e0d4507830d3546c`. The private 1,460-byte archive has SHA-256 `f3e2412e784c73c2bc2ea1b0b75a811b541358bf10047d193829d97017ac522f`. The lab checked the stock recovery archive and kept a copy alongside the trial. The loader and its acceptance decision remain outside the model.

## Physical result

**No five-pulse signal was observed. The owner restored stock 1.2.1 successfully. Do not repeat this installation.** The operator manually selected the archived RF 07 file in MCC after entering Update with the two panel buttons. MCC displayed an error. The hub confirmed MCU Flash again. The operator then installed the official application and confirmed that the program returned.

| Measurement | RF 07 attempt | Official recovery |
| --- | ---: | ---: |
| DFU replies | 30 | 6,048 |
| Ordered busy and idle pairs | 14 | 3,023 |
| Final GETSTATUS | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| Disconnect to reconnect | 104.494 ms | 125.228 ms |
| Reconnect to enumeration start | 100.210 ms | 100.473 ms |
| Reconnect to profile | 322.849 ms | 330.799 ms |
| Verified configuration | MCU Flash, 27 bytes | Normal, 215 bytes |

The USBHUB3 trace includes only one disconnect and one reconnect in each transfer window. It recorded no lost events or real-time buffers. The independent hub observer verified normal → MCU Flash → MCU Flash → normal over 9,423 samples. Both timing columns above come from USBHUB3 only. The DFU reader logged device replies separately and did not capture image bytes. The two clocks cannot place the first application instruction relative to the last GETSTATUS.

The 104.494 ms interval is shorter than the modeled 602 ms delay. Under the assumed clock and reset behavior a full RF 07 run starting at that disconnection would keep the line detached longer. The observed reconnection led to a sustained loader profile. This rules out a matching visible pulse train in that window. It cannot distinguish a loader decision from a reset before signaling, a timing or peripheral mismatch or filtered short events. The 20.734 ms difference between single trials does not measure time spent in application code. The earlier physical calibration covered ordinary power cycles only.

The first non-elevated capture reader left its elevated USBPcap helper alive after stopping. The owner approved closing that exact child before recovery. The second reader started elevated directly. Verify the capture process tree has exited after each session. No monitor remained after recovery.

The [portable record](../tests/fixtures/port-pulse-trial.json) contains hashes and timing summaries. Replay the local archives with the following commands.

```powershell
python tools/port_pulse_evidence.py
python tools/port_marker.py out/edges-05251169afc5/events.jsonl
python -m unittest tools.test_port_pulse_evidence
```
