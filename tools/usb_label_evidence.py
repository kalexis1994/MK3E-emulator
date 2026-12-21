"""Validate the two Update runs and compare the public labels with normal operation."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .port_edge_report import require
else:
    from port_edge_report import require


def verify(update, repeated, hub, normal, events):
    idle = dict(event="GETSTATE", reply_hex="02", state=2)
    require(update == repeated and update["profile"] == "update" and update["profile_stable"]
            and update["language"] == 0x409 and update["initial"] == idle, "Different Update reads")
    require(hub["languages"] == normal["languages"] == [0x409] and normal["stage"] == "normal"
            and normal["driver"]["labels_match"] and normal["driver"]["configuration_matches"],
            "Incomplete profile comparison")
    known = {1: hub["manufacturer"], 2: hub["product"], 6: hub["interface_label"]}
    require(update["advertised"] == [dict(index=i, text=s) for i, s in known.items()],
            "Advertised label mismatch")
    require(update["optional"] == [dict(**r, state_after=idle) for r in hub["additional_labels"]]
            and [r["index"] for r in hub["additional_labels"]] == [4, 5], "Optional label mismatch")
    texts = {**known, **{r["index"]: r["text"] for r in hub["additional_labels"]}}
    require([r["event"] for r in events[:4]] == ["starting", "public_reads", "listening", "calibrated"]
            and events[-2:] == [dict(event="labels_checked", count=3), dict(event="stopped", replies=16, frames=32)]
            and len(events) == 22, "Expected two complete rounds")
    previous = 0
    for index, row in zip([0, 1, 2, 6, 4, 0, 5, 0]*2, events[4:-2], strict=True):
        require(previous <= row["time_us"] - row["duration_us"] < row["time_us"], "Bad timing")
        previous = row["time_us"]
        if index:
            expected = dict(event="descriptor", value=768+index, requested=256,
                            returned=2+len(texts[index].encode("utf-16-le")))
        else:
            expected = idle
        require(all(row[k] == v for k, v in expected.items()), "Unexpected USB response")


def replay(folder):
    def read(name):
        return json.loads((folder / (name + ".json")).read_bytes())

    raw = (folder / "events.jsonl").read_bytes()
    events = [json.loads(line) for line in raw.splitlines()]
    hub, normal = read("hub-labels"), read("normal-midi")
    verify(read("labels"), read("repeat"), hub, normal, events)
    keys = ("manufacturer", "product", "interface_label", "additional_labels")
    return dict(language=0x409, update={k: hub[k] for k in keys},
                normal={k: normal[k] for k in (*keys, "midi_labels")},
                update_trace_sha256=sha256(raw).hexdigest(), update_rounds=2, events=events)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    print(json.dumps(replay(parser.parse_args().folder), indent=2))
