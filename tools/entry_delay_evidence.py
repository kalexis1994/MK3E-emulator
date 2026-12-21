"""Reproduce the RF 08 and official recovery measurements from private paired logs."""
import json

if __package__:
    from . import paired_usb_report as paired
    from .bank_display_trial import ROOT, ENTRY_DELAY, require, verify
    from .entry_delay_report import classify
else:
    import paired_usb_report as paired
    from bank_display_trial import ROOT, ENTRY_DELAY, require, verify
    from entry_delay_report import classify

ATTEMPT = ROOT / "out/paired-9075b8684327"
RECOVERY = ROOT / "out/paired-3914a33f52fb"


def recovery(metadata, edges, usb):
    timing = paired.transfer(metadata, edges, usb)
    summary, languages = paired.manifestation(usb)
    pairs = summary["leading_busy_idle_pairs"]
    require(timing["stage"] == "normal" and pairs == 3023, "Missing official recovery")
    elapsed = timing["manifest_to_disconnect_us"] + timing["detached_us"] + timing["connect_to_profile_us"]
    final = summary["last_getstatus"]
    require(summary["longest_getstatus"]["ordinal"] == 1, "Unexpected official timing")
    return dict(pairs=pairs, terminal_reply=final["reply_hex"], timing=timing,
                initial_states=summary["getstate"], first_status_us=summary["longest_getstatus"]["duration_us"],
                dfu_replies=summary["total_replies"],
                hashes=[metadata["edges_sha256"], metadata["status_sha256"]],
                max_skew_us=metadata["max_skew_us"], manifest_to_profile_us=elapsed,
                language_after_manifest_us=[r["time_us"]-final["time_us"] for r in languages])


def replay():
    package = verify(ENTRY_DELAY.path.read_bytes(), ENTRY_DELAY)
    diagnostic = paired.replay(ATTEMPT, analyze=classify)
    restored = paired.replay(RECOVERY, analyze=recovery)
    return dict(package=package, diagnostic=diagnostic, recovery=restored,
                flash_contents_verified=False, application_entered=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
