// Group references to a fixed list of user-visible update messages. No executable output.
//@category RackForge
import com.google.gson.GsonBuilder;
import ghidra.app.script.GhidraScript;
import ghidra.app.util.PseudoDisassembler;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

public class MccStatus extends GhidraScript {
    private static final String EXPECTED = "dd28d192c9b057f8ff994f50512d852f76b45378317499de09e432d6033aaf8e";
    private static final List<String> MESSAGES = List.of(
        "KeyLab Essential Mk3", "Select Firmware binary file",
        "Invalid Firmware File", "Firmware files must fit this format: ",
        "Invalid info.json in firmware package. Image productid unknown.",
        "Firmware file not found.", "Failed to load firmware file '",
        "Failed to enter DFU mode for device.", "DFUUpdater Init with PID ",
        "DFU Status is OK. The device may have been disconected.",
        "Failed to load firmware file into device memory.", "Failed to start firmware ",
        "Firmware Update Progress: ", "Firmware Update failed. Please reboot your device and retry.",
        "Beginning firmware burn...", "Firmware burn completed.",
        "The burn process completed successfully.", "Checking upgrade success...",
        "Firmware Update Success", "Firmware Update Error", "The unit has not been reboot.",
        "Please reboot the device manually to end the installation.",
        " has been correctly rebooted after a firmware update.",
        "Bootloader mode detected", "Device currently in bootloader mode.",
        "Could not get firmware revision."
    );

    public void run() throws Exception {
        if (!EXPECTED.equalsIgnoreCase(currentProgram.getExecutableSHA256()))
            throw new IllegalArgumentException("Expected local MCC 1.23.1.152");
        var mem = currentProgram.getMemory();
        var rdata = mem.getBlock(".rdata");
        var groups = new LinkedHashMap<Long, Set<String>>();
        var sites = new HashMap<String, List<Long>>();
        var counts = new LinkedHashMap<String, Integer>();
        var unmatched = new ArrayList<String>();
        var labels = new HashMap<Long, String>();
        long base = currentProgram.getImageBase().getOffset();
        for (var message : MESSAGES) {
            monitor.checkCancelled();
            // Some labels continue with another line or a second sentence.
            byte[] needle = ("\0" + message).getBytes(StandardCharsets.US_ASCII);
            var cursor = rdata.getStart();
            int found = 0;
            while (cursor.compareTo(rdata.getEnd()) <= 0) {
                var addr = mem.findBytes(cursor, rdata.getEnd(), needle, null, true, monitor);
                if (addr == null) break;
                labels.put(addr.getOffset() + 1 - base, message);
                found++;
                cursor = addr.add(needle.length);
            }
            if (found == 0) unmatched.add(message);
            counts.put(message, 0);
        }
        // Group only direct references inside Windows x64 runtime function ranges.
        // A compiler may split a source function across several such ranges.
        var ranges = new TreeMap<Long,Long>();
        var pdata = mem.getBlock(".pdata");
        for (long i = 0; i + 12 <= pdata.getSize(); i += 12) {
            var at = pdata.getStart().add(i);
            long begin = Integer.toUnsignedLong(mem.getInt(at));
            long end = Integer.toUnsignedLong(mem.getInt(at.add(4)));
            if (begin < end) ranges.put(begin, end);
        }
        var text = mem.getBlock(".text");
        long start = text.getStart().getOffset() - base;
        byte[] code = new byte[Math.toIntExact(text.getSize())];
        if (mem.getBytes(text.getStart(), code) != code.length) throw new IllegalStateException("Partial .text");
        var le = ByteBuffer.wrap(code).order(ByteOrder.LITTLE_ENDIAN);
        var decoder = new PseudoDisassembler(currentProgram);
        for (int i = 0; i + 7 <= code.length; i++) {
            if ((i & 65535) == 0) monitor.checkCancelled();
            if ((code[i] != 0x48 && code[i] != 0x4c) || code[i+1] != (byte)0x8d ||
                (code[i+2] & 0xc7) != 5) continue;
            long pc = start + i;
            var message = labels.get(pc + 7 + le.getInt(i + 3));
            if (message == null) continue;
            var range = ranges.floorEntry(pc);
            if (range == null || pc + 7 > range.getValue()) continue;
            var ins = decoder.disassemble(text.getStart().add(i));
            if (ins == null || ins.getLength() != 7 || !ins.getMnemonicString().equalsIgnoreCase("LEA")) continue;
            groups.computeIfAbsent(range.getKey(), ignored -> new TreeSet<>()).add(message);
            sites.computeIfAbsent(message, ignored -> new ArrayList<>()).add(pc);
            counts.merge(message, 1, Integer::sum);
        }
        if (groups.isEmpty()) throw new IllegalStateException("No direct references in runtime functions");
        var report = new LinkedHashMap<String,Object>();
        report.put("version", "1.23.1.152");
        report.put("sha256", EXPECTED);
        report.put("scope", "Selected ASCII message prefixes with direct RIP-relative LEA references in Windows x64 runtime ranges. No order, model attribution or observed device response.");
        report.put("messages_within_same_runtime_range", groups.values().stream().filter(g -> g.size() > 1).toList());
        report.put("instruction_reference_counts", counts);
        report.put("strings_not_found", unmatched);
        report.put("startup_observations", new MccStartup(currentProgram, ranges, sites, monitor).inspect());
        Files.writeString(Path.of(getScriptArgs()[0], "mcc-status.json"), new GsonBuilder().setPrettyPrinting().create().toJson(report));
        println("MCC status groups written");
    }
}
