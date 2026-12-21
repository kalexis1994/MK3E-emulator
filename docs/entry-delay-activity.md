# RF 08 repeat with a passive USB activity window

The owner selected the same RF 08 package in MCC. Its SHA-256 matched the [first trial](entry-delay-trial.md). MCC reported an error and the KeyLab returned to Update. The verified official 1.2.1 recovery restored the logo, program and normal 215-byte USB configuration. The observers stopped after each transfer.

## What the host observed

The [paired evidence](../tests/fixtures/entry-delay-activity.json) uses the last successful GETSTATUS completion as time zero. Both terminal replies were 00 01 00 00 07 00. The observers saw no candidate pulse train on RF 08. Maximum sampled clock deviation was 112 µs for RF 08 and 18 µs for recovery. Neither USBHUB3 log reported lost events. The activity windows did not overflow.

| Event or interval | RF 08 repeat | Official recovery |
| --- | ---: | ---: |
| First control submission after state 7 | 17.014 ms | 30.826 ms |
| Port disconnect | 516.133 ms | 530.864 ms |
| First control completion | 516.289 ms | 531.036 ms |
| Submission to disconnect | 499.119 ms | 500.038 ms |
| Time detached | 104.452 ms | 125.277 ms |
| New profile | Update at 937.619 ms | Normal at 987.628 ms |
| Failed completion relative to new profile | +4.451 ms | +4.445 ms |

The final status to disconnect interval differed by 14.731 ms. The first submission accounts for 13.812 ms of this difference. Measuring from submission leaves 0.919 ms difference. Both paths include the half-second interval. Host scheduling, driver work and device behavior could all contribute. The host timestamps do not place a device action within 156 or 172 µs of disconnect. Those are the offsets between two different capture sources.

**Asymmetric instrumentation matters.** For RF 08 only the submission and completion times were retained. There is no transaction match. Before recovery the observer gained an in-memory match of the first control setup and completion using the [USBPcap IRP identifier](https://desowin.org/usbpcap/captureformat.html). It retains neither the identifier nor the data. The official transaction lasted 500.210 ms and matched no entry in the small index-zero request table. The label `other` cannot establish a vendor request, a particular command, or that both transfers used the same request. Request family and direction were added after recovery and are absent from both logs.

Each transfer has one failed completion after its returning profile, including the successful restoration. That event alone cannot diagnose an image rejection. The 20.825 ms difference while detached agrees in direction and approximate size with [the earlier experiments](after-manifestation.md#hub-reset-changes-across-fifteen-reconnects). Device execution during this interval remains unobserved.

From the first GETSTATE submission through the new Update profile took 1125.531 ms, including the entire observed transfer. Under the [RF 08 clock and entry assumptions](entry-delay-trial.md), this is shorter than the conditional countdown minimum of 2097.152 ms. This rules out completing the countdown on that path. The observations cannot distinguish skipping the reset handler from executing a prefix and returning early.

## Relating the timeline to software

The local MCC executable matched the hash pinned by [MccStatus](../tools/ghidra/MccStatus.java). Offline x64 inspection located the messages for load failure, start failure, programming progress and status following disconnection in the same runtime function beginning at RVA 0x4A3430. The routine makes indirect calls through an object supplied by the caller. Its last observed call through slot 0x80 follows the progress and status string references in address order. That slot also appears on earlier paths. Static order does not identify the branch taken. The executable contains names for starting a DFU download, checking status and ending a DFU operation. The [later official run](official-update-timeline.md) matched the predicted application-mode setup. The RF 08 setup remains unidentified.

The [official application](firmware-map.md) begins at 0x08007800. The archive omits the loader preceding it. Application emulation starts after the handoff being investigated. A host-side diagnosis should correlate a named updater operation with a matching setup and completion before interpreting any wait. Establishing guest entry still requires an independent observation specific to the guest. Replaying identical status polls in idle mode cannot recover that missing evidence.

## Offline replay

Run `python -m unittest tools.test_entry_delay_activity tools.test_usb_activity` for portable checks. On the original capture PC, `python tools/entry_delay_activity.py` checks both paired recordings and regenerates the record. The private log folders remain outside version control.
