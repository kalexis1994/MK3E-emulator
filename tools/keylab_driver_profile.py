"""Read the installed KeyLab driver package settings. No device handles or serials in reports."""
from hashlib import sha256
import os
from pathlib import Path
import re

if __package__:
    from .mcc_host_image import require
else:
    from mcc_host_image import require

PACKAGE_HASH = "bcde0be6866335cc9e3f3b4ad78c648f1949389121368b7f33cc067d38df4582"
MODEL = r"USB\VID_1C75&PID_028C"
SERVICE = "arturiausbmidi"


def installed_driver():
    import winreg
    key = rf"SYSTEM\CurrentControlSet\Services\{SERVICE}"
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key) as service:
        value = winreg.QueryValueEx(service, "ImagePath")[0]
    path = Path(value.replace(r"\SystemRoot", os.environ["SystemRoot"]))
    require(path.is_absolute() and path.name.lower() == SERVICE + ".sys", "Unexpected service path")
    return path


def installed_protocol():
    import winreg
    values = []
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, rf"SYSTEM\CurrentControlSet\Enum\{MODEL}") as model:
        for i in range(winreg.QueryInfoKey(model)[0]):
            with winreg.OpenKey(model, winreg.EnumKey(model, i)) as device:
                if winreg.QueryValueEx(device, "Service")[0].lower() != SERVICE:
                    continue
                with winreg.OpenKey(device, "Device Parameters") as parameters:
                    value, kind = winreg.QueryValueEx(parameters, "DFUProtocol")
                    require(kind == winreg.REG_DWORD, "Unexpected protocol value type")
                    values.append(value)
    require(len(set(values)) == 1, "No unique protocol for this model")
    return values[0]


def package_profile(path):
    data = path.read_bytes()
    require(sha256(data).hexdigest() == PACKAGE_HASH, "Unexpected installation file")
    sections = {"": []}
    current = ""
    for line in data.decode("utf-16").splitlines():
        line = line.partition(";")[0].strip()
        if line.startswith("["):
            current = line.strip("[]")
            sections[current] = []
        elif line:
            sections[current].append(line)
    model_section, = [key for key in sections if key.startswith("_Models.ntamd64")]
    model, = [line for line in sections[model_section] if line.endswith("," + MODEL)]
    install = model.split("=")[1].split(",")[0].strip() + ".ntamd64"
    registry, = [line.split("=")[1].strip() for line in sections[install+".HW"] if line.startswith("AddReg")]
    protocol, = [int(m[1]) for line in sections[registry]
                 if (m := re.fullmatch(r'HKR,"","DFUProtocol",%REG_DWORD%,(\d+)', line))]
    observed = installed_protocol()
    require(observed == protocol == 2, "Unexpected driver protocol")
    return dict(package_sha256=PACKAGE_HASH, install=install, package_protocol=protocol,
                installed_protocol=observed)
