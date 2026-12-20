// Inspect the lab's ARM ELF or list standard Windows transport imports only.
//@category RackForge
import com.google.gson.GsonBuilder;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.symbol.SymbolIterator;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

public class SmallLabAudit extends GhidraScript {
    private String hex(long value) { return String.format("0x%08X", value); }

    private void inspectLab(Map<String,Object> out) throws Exception {
        var memory = currentProgram.getMemory();
        if (!currentProgram.getLanguageID().toString().equals("ARM:LE:32:Cortex")) {
            throw new IllegalArgumentException("Expected ARM Cortex");
        }
        long base = 0x08007800L;
        if (memory.intersects(toAddr(0x08000000L), toAddr(base - 1))) {
            throw new IllegalStateException("Memory overlaps reserved prefix");
        }
        var blocks = new ArrayList<Map<String,Object>>();
        for (MemoryBlock b : memory.getBlocks()) {
            if (!b.getStart().getAddressSpace().equals(toAddr(base).getAddressSpace())) continue;
            blocks.add(Map.of("name", b.getName(), "start", hex(b.getStart().getOffset()),
                "bytes", b.getSize(), "executable", b.isExecute(), "writable", b.isWrite()));
        }
        out.put("blocks", blocks);
        out.put("reserved_prefix_mapped", false);
        out.put("stack", hex(Integer.toUnsignedLong(memory.getInt(toAddr(base)))));
        var entries = new TreeMap<String,Object>();
        for (var vector : Map.of("reset", 1, "systick", 15, "usb_irq8", 24).entrySet()) {
            long raw = Integer.toUnsignedLong(memory.getInt(toAddr(base + vector.getValue() * 4L)));
            Address target = toAddr(raw & ~1L);
            var block = memory.getBlock(target);
            if ((raw & 1L) == 0 || block == null || !block.isExecute()) {
                throw new IllegalStateException("Invalid Thumb vector " + vector.getKey());
            }
            var function = currentProgram.getFunctionManager().getFunctionAt(target);
            entries.put(vector.getKey(), Map.of("vector", hex(raw), "entry", target.toString(),
                "symbol", function == null ? "unresolved" : function.getName(),
                "decoded", getInstructionAt(target) != null));
        }
        out.put("vectors", entries);
        out.put("functions", currentProgram.getFunctionManager().getFunctionCount());
        out.put("scope", "Local diagnostic ELF only. No loader, USB hardware or physical WRP.");
    }

    private void inspectImports(Map<String,Object> out) {
        var imports = new TreeSet<String>();
        SymbolIterator iter = currentProgram.getSymbolTable().getExternalSymbols();
        while (iter.hasNext()) {
            String name = iter.next().getName();
            if (name.matches("(?i)(midi(In|Out).*|WinUsb_.*|HidD_.*|libusb_.*|DeviceIoControl|SetupDi.*)")) {
                imports.add(name);
            }
        }
        out.put("standard_transport_imports", imports);
        out.put("scope", "Static imports only. No protocol, observed transfer or acceptance inferred.");
    }

    @Override public void run() throws Exception {
        var report = new LinkedHashMap<String,Object>();
        String name = currentProgram.getName();
        report.put("file", name);
        report.put("sha256", currentProgram.getExecutableSHA256());
        report.put("language", currentProgram.getLanguageID().toString());
        switch (name) {
            case "SMALL-diagnostic-lab.elf": inspectLab(report); break;
            case "MIDI Control Center.exe":
            case "updater.exe": inspectImports(report); break;
            default: throw new IllegalArgumentException("Unrecognized audit input");
        }
        Path output = Path.of(getScriptArgs()[0], name + ".json");
        Files.writeString(output, new GsonBuilder().setPrettyPrinting().create().toJson(report));
        println("Verified report " + output.getFileName());
    }
}
