"""Check configuration isolation using disposable files only."""
from pathlib import Path, PureWindowsPath
from tempfile import TemporaryDirectory
import unittest

from tools.mcc_log_session import session_config, temporary_config


class MccLogSessionTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.folder = Path(directory.name)
        self.target = self.folder / "log.conf"
        self.original = (b"//OutputFile      LogMCC\r\n//ExtendedFilename 0\r\n//DebugAllFlag    0\r\n"
                         b"init            warning\r\nexit            warning\r\ndownload        notice\r\n")
        self.path = PureWindowsPath("C:/private/session/startup.log")
        self.enabled = session_config(self.original, self.path)
        self.target.write_bytes(self.original)

    def activate(self):
        return temporary_config(self.target, self.folder, self.original, self.enabled)

    def test_automatic_restoration_on_error(self):
        with self.assertRaises(TimeoutError):
            with self.activate():
                self.assertEqual(self.target.read_bytes(), self.enabled)
                self.assertIn(b"usb             debug", self.enabled)
                self.assertIn(b"DebugAllFlag    0", self.enabled)
                raise TimeoutError()
        self.assertEqual(self.target.read_bytes(), self.original)
        self.assertEqual(list(self.folder.iterdir()), [self.target])

    def test_concurrent_edits_survive(self):
        with self.assertRaisesRegex(ValueError, "Concurrent edit"):
            with self.activate():
                self.target.write_bytes(b"owner edit")
        self.assertEqual(self.target.read_bytes(), b"owner edit")
        self.assertEqual((self.folder / "original.conf").read_bytes(), self.original)

    def test_reject_unsupported_paths_and_duplicate_settings(self):
        for name in ("relative", "C:/two words", "C:/x/../other", "C:/file\nextra"):
            with self.assertRaises(ValueError):
                session_config(self.original, PureWindowsPath(name))
        with self.assertRaises(ValueError):
            session_config(self.original * 2, self.path)
