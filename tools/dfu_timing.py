"""Compare the first DFU status wait across captured trials. Offline only."""
from dataclasses import dataclass
import json
from pathlib import Path
from statistics import median

if __package__:
    from .stock_history import PAGE, check
else:
    from stock_history import PAGE, check

FIXTURES = Path(__file__).resolve().parents[1] / "tests/fixtures"
# STM32G0B1 data sheet, table 48. Nominal comparison, not a device measurement.
TYPICAL_PAGE_US = 22_000
TRANSFER = 64


def fixture(name):
    return json.loads((FIXTURES / (name + ".json")).read_bytes())


def units(size, step):
    return (size + step - 1) // step


@dataclass(frozen=True)
class Capture:
    label: str
    size: int
    first_us: int
    digest: str


def checked_capture(label, size, summary):
    """Read both historical fixture layouts without treating raw counts as timing."""
    if "first_status_us" in summary:
        pairs, replies = summary["busy_idle_pairs"], summary["replies"]
        first, last = summary["first_status_us"], summary["last_reply"]
    else:
        pairs, replies = summary["leading_busy_idle_pairs"], summary["total_replies"]
        peak = summary["longest_getstatus"]
        check(peak["ordinal"] == 1 and peak["state"] == 4 and summary["getstate"] == [2],
              "First busy response is not the measured peak")
        first, last = peak["duration_us"], summary["last_getstatus"]["reply_hex"]
    check(first > 0 and size > 0 and pairs == units(size + TRANSFER, TRANSFER),
          "Missing busy/idle pair or wrong image length")
    check(last == "000100000700" and summary["status_codes"] == {"0": 2*pairs + 1}
          and replies == 2*pairs + 2, "Unexpected terminal reply or incomplete sequence")
    return Capture(label, size, first, summary["trace_sha256"])


def observations():
    # The separate UCX reference supplies byte counts only. Keep it out of the fit.
    stock_size = fixture("stock-ucx-1.2.1")["reference_application_bytes"]
    anchors = [checked_capture("stock-1", stock_size, fixture("stock-status-1.2.1")),
               checked_capture("stock-2", stock_size, fixture("stock-capture-second-pc")["status"])]
    trials = list(fixture("display-trials").values())
    trials.extend(fixture(name + "-trial") for name in ("gpio-display", "usb-entry", "port-pulse"))
    pairs = []
    for trial in trials:
        package = trial.get("package") if isinstance(trial.get("package"), dict) else trial
        label = package["version"]
        pairs.append((checked_capture(label, package["application_bytes"], trial["diagnostic"]),
                      checked_capture(label + "-recovery", stock_size, trial["recovery"])))
    return anchors, pairs


def paired_fit(pairs, step):
    """Fit one cost per unit to recovery-minus-attempt differences, with no intercept."""
    counts = [units(stock.size, step) - units(probe.size, step) for probe, stock in pairs]
    waits = [stock.first_us - probe.first_us for probe, stock in pairs]
    slope = sum(n*t for n, t in zip(counts, waits)) / sum(n*n for n in counts)
    residuals = [abs(t - slope*n) for n, t in zip(counts, waits)]
    return dict(unit_bytes=step, fitted_us_per_unit=round(slope, 4),
                maximum_absolute_error_us=round(max(residuals)))


def compare(anchors, pairs):
    stock = anchors + [recovery for _, recovery in pairs]
    all_runs = stock + [probe for probe, _ in pairs]
    check(len({r.digest for r in all_runs}) == len(all_runs), "Duplicate trace")
    check(len({r.size for r in stock}) == 1, "Mixed official builds")
    # Predict the custom observations from official-only measurements and ST's typical time.
    stock_pages = units(stock[0].size, PAGE)
    baseline = median(r.first_us for r in stock)
    rows = []
    for probe, recovery in pairs:
        pages = units(probe.size, PAGE)
        difference = (stock_pages - pages) * TYPICAL_PAGE_US
        prediction = baseline - difference
        rows.append(dict(version=probe.label, application_bytes=probe.size, pages=pages,
                         first_us=probe.first_us, recovery_us=recovery.first_us,
                         predicted_us=prediction, prediction_error_us=probe.first_us-prediction,
                         paired_error_us=recovery.first_us-probe.first_us-difference))
    return dict(stock_runs=len(stock), stock_pages=stock_pages, stock_median_us=baseline,
                stock_range_us=[min(r.first_us for r in stock), max(r.first_us for r in stock)],
                typical_page_us=TYPICAL_PAGE_US, page_bytes=PAGE, trials=rows,
                paired_models=[paired_fit(pairs, step) for step in (1, TRANSFER, 1024, PAGE, 4096)],
                prefix_changes_page_count=any(units(r.size, PAGE) != units(r.size+TRANSFER, PAGE)
                                              for r in all_runs),
                erase_verified=False, flash_contents_verified=False, application_entered=None)


if __name__ == "__main__":
    print(json.dumps(compare(*observations()), indent=2))
