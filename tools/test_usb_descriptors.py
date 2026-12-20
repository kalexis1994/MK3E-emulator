"""Offline validation using the private ARM simulator reports. No hub access."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from tools import usb_descriptors as usb
from tools import mcc_compatibility as mcc


class DescriptorTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        output = usb.OUT / "private-usb"
        report = json.loads((output / "native-lcd.json").read_text())
        cls.capture = report["usb_controller"]["simulated_descriptors"]
        rehearsal = json.loads((output / "rehearse-install.json").read_text())
        cls.profiles = rehearsal["bank_diagnostic"]["profiles"]

    def test_all_simulated_labels(self):
        usb.validate("private-test", self.capture)
        labels = {row["private_configuration_string"] for row in self.profiles}
        self.assertEqual(labels, usb.PRIVATE_LABELS)
        for name in labels:
            usb.validate("private-test", dict(self.capture, configuration_name=name))

    def test_shared_id_is_insufficient(self):
        for key, other in [
            ("manufacturer", "Other"), ("product", "Other"),
            ("configuration_name", "SMALL 512 KiB single"),
            ("device", self.capture["device"][:16] + [3, 1]),
            ("configuration", self.capture["configuration"][:-1]),
        ]:
            with self.subTest(key=key), self.assertRaises(SystemExit):
                usb.validate("private-test", {**self.capture, key: other})

    def test_stock_modes_are_separate(self):
        for stage in ("normal", "update", "restored"):
            file = "physical-update-usb.json" if stage == "update" else "physical-usb.json"
            stock = json.loads((usb.ROOT / "tests/fixtures" / file).read_text())
            usb.validate(stage, stock)
            with self.assertRaises(SystemExit):
                usb.validate("private-test", stock)
            with self.assertRaises(SystemExit):
                usb.validate(stage, self.capture)

    def test_application_identity_is_separate_from_update_mode(self):
        captures = usb.ROOT / "tests/fixtures"
        normal = mcc.read(captures / "physical-usb.json")
        update = mcc.read(captures / "physical-update-usb.json")
        updater = dict(updaterUsbVendorId=7285, updaterUsbProductId=652, firmwareFilePattern="*.kle3")
        row = dict(sku=mcc.SKU, usbProductId=652, firmwareUpdater=updater)
        profile = {"usbVendorId": 7285, "alternatives": [row]}
        report = mcc.compare(profile, normal, update, self.capture)
        diagnostic = report["profiles"]["diagnostic_simulated"]
        self.assertFalse(diagnostic["matches_mcc_id"])
        self.assertFalse(diagnostic["advertises_dfu"])
        self.assertTrue(diagnostic["advertises_midi_streaming"])
        self.assertEqual(report["mcc_custom_package_acceptance"], "unknown")
        with self.assertRaises(ValueError):
            mcc.compare(profile, update, normal, self.capture)
        with self.assertRaises(ValueError):
            mcc.compare(profile, normal, update, dict(self.capture, configuration=[0] * 9))
        with self.assertRaises(ValueError):
            mcc.compare(dict(profile, alternatives=[row, row]), normal, update, self.capture)

    def test_shared_updater_does_not_establish_reboot(self):
        updater = dict(name="mfreak", userRebootMessage="", extraParameters="not for export")
        row = dict(sku=mcc.SKU, usbProductId=652, firmwareUpdater=updater)
        profile = dict(name="KeyLab Essential Mk3", alternatives=[row])
        obs = dict(manager="MFreakDevManager", check_message_owner="MFreakFWUpdater",
                   model_literals_before_construction=["MicroFreak", "microfreak"])
        report = dict(version="1.23.1.152", startup_observations=obs)
        evidence = mcc.startup_evidence(profile, report)
        self.assertFalse(evidence["profile_name_matches_wait_literal"])
        self.assertFalse(evidence["sku_matches_wait_literal"])
        self.assertFalse(evidence["manual_reboot_message_configured"])
        self.assertNotIn("not for export", json.dumps(evidence))
        for literal in obs["model_literals_before_construction"]:
            synthetic = mcc.startup_evidence(dict(profile, name=literal), report)
            self.assertTrue(synthetic["profile_name_matches_wait_literal"])
            self.assertFalse(synthetic["runtime_wait_observed"])
            self.assertEqual(synthetic["application_startup_confirmed_by_mcc"], "unknown")
            self.assertEqual(synthetic["keyboard_loader_acceptance"], "unknown")
        with self.assertRaises(ValueError):
            mcc.startup_evidence(dict(profile, alternatives=[row, row]), report)
        with self.assertRaises(ValueError):
            wrong = dict(obs, check_message_owner="MBruteFWUpdater")
            mcc.startup_evidence(profile, dict(report, startup_observations=wrong))

    def test_same_port_required_before_read(self):
        row = dict(parent="test", port=1, id=usb.PRIVATE_ID, status="OK")
        with TemporaryDirectory() as tmp, patch.object(usb, "OUT", Path(tmp)), \
                patch("sys.argv", ["usb_descriptors", "private-test"]), \
                patch.object(usb, "capture") as capture, patch.object(usb, "targets", return_value=[row]):
            with self.assertRaises(SystemExit):
                usb.main()
            for selection in (dict(row, port=2), row):
                (Path(tmp) / "usb-location.local").write_text(usb.port_key(selection))
                if selection != row:
                    with self.assertRaises(SystemExit):
                        usb.main()
                    capture.assert_not_called()
                else:
                    capture.return_value = self.capture
                    with patch("builtins.print"):
                        usb.main()
                    capture.assert_called_once_with(row, "private-test")
