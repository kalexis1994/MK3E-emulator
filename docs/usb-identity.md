# SMALL USB identity and bank diagnostics

## Local check

Start `OpenNativeLab.cmd`. While the RF waiting screen is visible, hold Enter or press and hold the main encoder without dragging. Release to return. When SMALL is connected the encoder remains a navigation input. The lab shows synthetic data. Its default 256 KiB single-bank screen does not identify the owner's hardware.

The application samples the [candidate factory and option fields](native-lcd.md) once. The LCD, the fixed 0x53 report and the optional USB configuration string all use that snapshot. The display can survive a failed USB clock if the application, display clock, SPI and button scan are working. Unknown combinations stay unknown. The simulator compares six distinct SPI screens and checks the configuration strings against the expected profiles.

## Two builds

The standard build has zero VID and PID placeholders and keeps D+ off. The private build uses [pid.codes 1209/0001](https://pid.codes/1209/0001/). **This shared ID is for private in-house tests only. Do not manufacture, sell or redistribute devices using this pair.** It is neither unique nor registered to RackForge. It only affects the independent application. The original updater target remains Arturia 1C75:028C.

Run these PowerShell commands from the emulator repository with the usual build environment and the official package available. The last command restores the default launcher binary.

```powershell
./build.ps1 run --locked --features private-usb-test -- native-lcd --output out/private-usb
./build.ps1 run --locked --features private-usb-test -- rehearse-install --output out/private-usb
./build.ps1 run --locked --features private-usb-test -- package-audit --output out/private-usb
python tools/mcc_compatibility.py
python -m unittest tools.test_usb_descriptors
./build.ps1 build --locked --bin keylab61-lab
```

The reports in `out/private-usb` cover simulated enumeration, bank labels, startup and a RAM rehearsal. No USB device is needed. These commands never produce a custom MCC package.

| Synthetic factory profile | Configuration string |
|---|---|
| 256 KiB single | SMALL 256 KiB single |
| 256 KiB dual | SMALL 256 KiB dual 1-2 or 2-1 |
| 512 KiB dual | SMALL 512 KiB dual 1-2 or 2-1 |
| Unsupported combination | SMALL geometry unknown |

## Physical evidence still needed

The [existing captures](hardware-validation.md#normal-and-update-mode-on-the-same-unit) contain no bank configuration. Request the MCU reference, board revision, flash capacity, dual-bank option and bank order from Arturia or an authorized service center. A part number alone may leave the configured options unresolved. The [support draft](arturia-hardware-inquiry.md) also requests the loader contract, erased ranges and recovery guidance. The [acceptance notes](update-package.md#what-an-attempted-update-could-establish) explain why an unsuccessful update cannot measure those values.

Only if an approved execution route becomes available could the independent application supply a reading. The Windows reader's `private-test` stage checks the same port as a preceding normal capture. It requires a matching device descriptor and complete 124-byte configuration before reading the manufacturer, product and configuration strings. It accepts only RackForge, RackForge SMALL Lab and one of the six expected labels. This filters accidental collisions. It does not authenticate a device. No serial, vendor request, DFU transfer or arbitrary memory read is needed. There has been no physical test of this stage.

For an exclusive identity, [pid.codes](https://pid.codes/howto/) requires a public, appropriately licensed project and may request justification for firmware-only submissions. A [USB-IF vendor ID](https://www.usb.org/getting-vendor-id) is a paid route. No registration, publication or purchase has been made.
