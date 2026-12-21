"""Replay the single RF 07 experiment and its paired stock restoration offline."""
import json

if __package__:
    from .bank_display_trial import PORT_PULSE, ROOT, require, verify
    from .keylab_status_report import report as status
    from .port_edge_report import report as connections
    from .port_marker import inspect
else:
    from bank_display_trial import PORT_PULSE, ROOT, require, verify
    from keylab_status_report import report as status
    from port_edge_report import report as connections
    from port_marker import inspect

OUT = ROOT / "out"
EDGES = OUT / "edges-05251169afc5/events.jsonl"
HUB = OUT / "boot-20261221T012825727829Z/events.jsonl"
DIAGNOSTIC = OUT / "status-eaf46f98f09a/events.jsonl"
RECOVERY = OUT / "status-7cacf01b68e2/events.jsonl"


def replay():
    package = verify(PORT_PULSE.path.read_bytes(), PORT_PULSE)
    observed = connections(EDGES, HUB)
    require(observed["verified_stages"] == ["normal", "update", "update", "normal"],
            "Unexpected paired profile sequence")
    simulation = PORT_PULSE.path.parent / "simulation.json"
    require(json.loads(simulation.read_bytes())["payload_sha256"] == PORT_PULSE.digest
            and inspect(simulation, simulated=True)["synthetic_match"], "Wrong RF 07 simulation")
    marker = inspect(EDGES)
    require(marker["candidate_start_us"] == [], "Unexpected timing candidate")
    diagnostic = status(DIAGNOSTIC)
    recovery = status(RECOVERY)
    cycles = observed["cycles"]
    return dict(package=package, port=observed, diagnostic=diagnostic, recovery=recovery,
                candidate_start_us=marker["candidate_start_us"],
                diagnostic_detached_us=cycles[1]["connected_us"]-cycles[1]["detached_us"],
                recovery_detached_us=cycles[2]["connected_us"]-cycles[2]["detached_us"],
                same_final_reply=diagnostic["last_getstatus"]["reply_hex"] == recovery["last_getstatus"]["reply_hex"],
                clocks_synchronized=False, application_entered=None, flash_contents_verified=False)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
