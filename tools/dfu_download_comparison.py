"""Compare one observed DFU download to a local KeyLab 61 member in memory."""
from hashlib import sha256
from io import BytesIO
import json
from zipfile import BadZipFile, ZipFile
from zlib import error as CompressionError

BLOCK_BYTES = 64
MAX_PACKAGE_BYTES = 4 * 1024 * 1024
MAX_MEMBER_BYTES = 1024 * 1024


def read_bounded(archive, name, limit):
    entry = archive.getinfo(name)
    if not 0 < entry.file_size <= limit or entry.flag_bits & 1:
        raise ValueError("Invalid reference entry")
    return archive.read(entry)


def select_member(raw):
    with ZipFile(BytesIO(raw)) as archive:
        names = archive.namelist()
        if len(names) != len(set(names)):
            raise ValueError("Ambiguous archive")
        manifest = json.loads(read_bounded(archive, "info.json", 16384))
        if manifest["vendorid"] != "0x1C75" or manifest["method"] != "dfu":
            raise ValueError("Unexpected vendor or update method")
        images = manifest["images"]
        selected = [item for item in images if str(item["productid"]) == "652"]
        if len(selected) != 1 or selected[0]["image_num"] != 0:
            raise ValueError("Expected one KeyLab 61 image")
        name = selected[0]["file_name"]
        if not name.endswith(".bin") or sum(i["file_name"] == name for i in images) != 1:
            raise ValueError("Ambiguous KeyLab member")
        return read_bounded(archive, name, MAX_MEMBER_BYTES)


def load_comparison(path):
    """Resolve the selected ZIP member before starting either capture worker."""
    try:
        if path.suffix.lower() != ".kle3" or not path.is_file():
            raise ValueError("Expected a local KLE3 file")
        with path.open("rb") as source:
            raw = source.read(MAX_PACKAGE_BYTES + 1)
        if len(raw) > MAX_PACKAGE_BYTES:
            raise ValueError("Oversized archive")
        return DownloadComparison(select_member(raw), sha256(raw).hexdigest())
    except (OSError, BadZipFile, CompressionError, ValueError, KeyError, TypeError, AttributeError, RuntimeError):
        raise ValueError("Cannot select a unique KeyLab 61 DFU reference") from None


class DownloadComparison:
    """Follow the observed MCC busy/idle cycle. Never persist OUT bytes or USB tokens."""

    def __init__(self, member, archive_digest):
        self._member = member
        self._digest = archive_digest
        self._phase = "initial_state"
        self._pending = None
        self._compared = 0
        self._equal = True
        self._failure = None

    def invalidate(self, reason):
        if self._failure is None:
            self._failure = reason

    def observe_setup(self, token, setup, payload, valid_extent):
        kind, request, _, interface, length = setup
        if self._failure:
            return
        if self._pending is not None:
            self.invalidate("overlapping_control")
            return
        if (kind, request) != (0x21, 1):
            if not kind & 0x80 and length and self._phase not in ("initial_state", "complete"):
                self.invalidate("unexpected_out")
            return
        if self._phase != "download" or interface != 0:
            self.invalidate("unexpected_download")
            return
        expected = min(BLOCK_BYTES, len(self._member) - self._compared)
        if not valid_extent or length != expected or len(payload) != expected:
            self.invalidate("unexpected_block_length")
            return
        end = self._compared + expected
        self._pending = (token, expected, self._member[self._compared:end] == payload)

    def observe_completion(self, token, successful):
        if self._pending is None:
            return
        submitted, length, equal = self._pending
        self._pending = None
        if token != submitted or not successful:
            self.invalidate("unconfirmed_download")
            return
        self._compared += length
        self._equal &= equal
        self._phase = "busy" if length else "manifest"

    def observe_reply(self, event, payload):
        if self._failure:
            return
        if event == "GETSTATE" and payload == b"\x02" and self._phase == "initial_state":
            self._phase = "download"
            return
        transitions = {"busy": (4, "idle"), "idle": (5, "download"), "manifest": (7, "complete")}
        if event != "GETSTATUS" or self._phase not in transitions:
            self.invalidate("unexpected_reply")
            return
        expected, following = transitions[self._phase]
        if payload[0] or payload[4] != expected:
            self.invalidate("unexpected_status")
            return
        self._phase = following

    def result(self):
        complete = (self._failure is None and self._phase == "complete"
                    and self._pending is None and self._compared == len(self._member))
        return dict(archive_sha256=self._digest, product_id=652, expected_bytes=len(self._member),
                    compared_bytes=self._compared, coverage_complete=complete,
                    bytes_match=self._equal if complete else None,
                    reason=None if complete else self._failure or "incomplete_download")
