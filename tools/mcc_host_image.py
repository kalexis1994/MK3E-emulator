"""Read-only PE32+ inspection of pinned MCC host components."""
from hashlib import sha256
from pathlib import Path
from struct import unpack_from

MCC = Path(r"C:\Program Files (x86)\Arturia\MIDI Control Center\MIDI Control Center.exe")
API = Path(r"C:\Program Files\Arturia\USBMidiDriver\x64\arturiausbmidiapi_x64.dll")
MCC_HASH = "dd28d192c9b057f8ff994f50512d852f76b45378317499de09e432d6033aaf8e"
API_HASH = "0d03da6c7a530c70fd0db18675e26cdd8ab74e3772e2d686201c73704f2b15ab"


def require(condition, message):
    if not condition:
        raise ValueError(message)


class HostImage:
    """All addresses are relative to the image base. Never load or execute either file."""

    def __init__(self, path, digest):
        self.data = path.read_bytes()
        require(sha256(self.data).hexdigest() == digest, "Unexpected host binary")
        import capstone
        self.decoder = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.decoder.detail = True
        pe, = unpack_from("<I", self.data, 60)
        machine, count = unpack_from("<HH", self.data, pe+4)
        optional = pe + 24
        require(machine == 0x8664 and unpack_from("<H", self.data, optional)[0] == 0x20b,
                "Expected x64 PE32+")
        self.base, = unpack_from("<Q", self.data, optional+24)
        table = optional + unpack_from("<H", self.data, pe+20)[0]
        self.sections = [unpack_from("<III", self.data, table+40*i+12) for i in range(count)]
        self.exports, _, self.imports = unpack_from("<III", self.data, optional+112)

    def offset(self, address):
        for start, size, position in self.sections:
            if start <= address < start+size:
                return position+address-start
        raise ValueError(f"Unmapped RVA {address:#x}")

    def read(self, address, pattern):
        return unpack_from("<"+pattern, self.data, self.offset(address))

    def text(self, address):
        start = self.offset(address)
        return self.data[start:self.data.index(b"\0", start)].decode("ascii")

    def pointer(self, address):
        return self.read(address, "Q")[0] - self.base

    def instruction(self, address):
        start = self.offset(address)
        return next(self.decoder.disasm(self.data[start:start+15], address, count=1))

    def expect(self, address, assembly):
        ins = self.instruction(address)
        require(f"{ins.mnemonic} {ins.op_str}" == assembly, f"Unexpected instruction at {address:#x}")

    def relative(self, address):
        ins = self.instruction(address)
        require("rip" in ins.op_str, "Expected RIP-relative reference")
        return ins.address + ins.size + ins.operands[-1].mem.disp

    def export(self, name):
        count, functions, names, ordinals = self.read(self.exports+24, "IIII")
        for i in range(count):
            if self.text(self.read(names+4*i, "I")[0]) == name:
                ordinal, = self.read(ordinals+2*i, "H")
                return self.read(functions+4*ordinal, "I")[0]
        raise ValueError("Missing export " + name)

    def import_name(self, slot):
        descriptor = self.imports
        while True:
            names, _, _, _, first = self.read(descriptor, "IIIII")
            require(names, "Unresolved import")
            descriptor += 20
            index = 0
            while entry := self.read(names+index, "Q")[0]:
                if first+index == slot:
                    return self.text(entry+2)
                index += 8
