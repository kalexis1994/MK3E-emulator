// Inspect reset and initialized-data extents in the five pinned archives only.
//@category RackForge
import com.google.gson.*;
import ghidra.app.script.GhidraScript;
import ghidra.app.util.PseudoDisassembler;
import ghidra.app.util.PseudoDisassemblerContext;
import ghidra.app.util.PseudoInstruction;
import java.io.ByteArrayInputStream;
import java.math.BigInteger;
import java.nio.*;
import java.nio.file.*;
import java.util.*;

public class Kle3ResetExtent extends GhidraScript {
    private byte[] raw;
    private ByteBuffer le;
    private int vectors, base, end;
    private PseudoDisassembler decoder;
    private final List<String> decoded = new ArrayList<>();

    private static void check(boolean ok, String msg) {
        if (!ok) throw new IllegalStateException(msg);
    }

    private int file(int address) {
        int offset = vectors + (address - base);
        check(address >= base && offset >= vectors && offset <= end - 4, "Outside application");
        return offset;
    }

    private PseudoInstruction thumb(int pc) throws Exception {
        file(pc);
        var context = new PseudoDisassemblerContext(currentProgram.getProgramContext());
        context.flowStart(toAddr(pc));
        context.setValue(currentProgram.getRegister("TMode"), BigInteger.ONE);
        var ins = decoder.disassemble(toAddr(pc), context, false);
        check(ins != null, "Undecodable Thumb instruction at " + Integer.toHexString(pc));
        decoded.add(ins.toString());
        return ins;
    }

    private int literal(int pc, int reg) throws Exception {
        var ins = thumb(pc);
        int op = Short.toUnsignedInt(le.getShort(file(pc)));
        check(ins.getLength() == 2 && ins.getMnemonicString().equalsIgnoreCase("ldr")
              && (op >>> 8) == 0x48 + reg, "Expected Thumb PC-relative LDR");
        return le.getInt(file(((pc + 4) & ~3) + (op & 255) * 4));
    }

    private void expect(int pc, int opcode) throws Exception {
        var ins = thumb(pc);
        check(ins.getLength() == 2 && Short.toUnsignedInt(le.getShort(file(pc))) == opcode,
              "Unexpected reset sequence at " + Integer.toHexString(pc));
    }

    private Map<String,Object> inspect(JsonObject entry) throws Exception {
        int start = entry.get("data").getAsInt();
        end = entry.get("end_exclusive").getAsInt();
        check(0 <= start && start < end && end <= raw.length, "Entry extent");
        // Locate the SCB literal and the immediately following relocation value.
        // Do not use the member's declared address, size or vector offset here.
        int anchor = -1;
        for (int pos = start; pos <= end - 8; pos++) {
            if (le.getInt(pos) == 0xe000ed00 && (le.getInt(pos + 4) >>> 24) == 8) {
                check(anchor < 0, "Ambiguous SCB literal");
                anchor = pos;
            }
        }
        check(anchor >= 0, "SCB literal absent");
        base = le.getInt(anchor + 4);
        vectors = -1;
        for (int pos = start; pos <= end - 8; pos++) {
            if (le.getInt(pos) != 0x20024000) continue;
            int reset = le.getInt(pos + 4);
            if ((reset & 1) == 0 || reset <= base || reset - base >= end - pos) continue;
            check(vectors < 0, "Ambiguous initial stack and reset");
            vectors = pos;
        }
        check(vectors >= 0, "No stack/reset pair");
        var mem = currentProgram.getMemory();
        var block = mem.createInitializedBlock("StockApp", toAddr(base),
            new ByteArrayInputStream(raw, vectors, end - vectors), end - vectors, monitor, false);
        block.setExecute(true);
        int reset = le.getInt(vectors + 4) & ~1;
        decoded.clear();
        check(literal(reset, 0) == le.getInt(vectors), "Stack mismatch");
        expect(reset + 2, 0x4685); // mov sp,r0
        var call = thumb(reset + 4);
        check(call.getLength() == 4 && call.getFlowType().isCall() && call.getFlows().length == 1,
              "Expected direct startup call");
        int init = Math.toIntExact(call.getFlows()[0].getOffset());
        check(file(init) == anchor - 8 && literal(init, 3) == 0xe000ed00 &&
              literal(init + 2, 2) == base, "Unexpected SCB setup");
        expect(init + 4, 0x609a); // str r2,[r3,#8] (VTOR)
        expect(init + 6, 0x4770); // bx lr
        int ram = literal(reset + 8, 0);
        int limit = literal(reset + 10, 1);
        int source = literal(reset + 12, 2);
        // Verify the entire word-copy loop, including the initial jump to
        // the bounds check, data direction, step and unsigned loop condition.
        int[] loop = {0x2300, 0xe002, 0x58d4, 0x50c4, 0x3304, 0x18c4, 0x428c, 0xd3f9};
        for (int i = 0; i < loop.length; i++) expect(reset + 14 + 2*i, loop[i]);
        check(ram >= 0x20000000 && limit > ram && limit <= le.getInt(vectors) &&
              ((source | ram | limit) & 3) == 0 && source >= base, "Invalid startup copy extent");
        int copy = limit - ram;
        int extent = Math.addExact(source - base, copy);
        int inferred = end - start - extent;
        check(vectors - start == inferred && vectors == entry.get("application").getAsInt()
              && inferred >= 20 && extent == le.getInt(start + 6) && base == le.getInt(start + 12),
              "Reset-derived extent disagrees with vector table, header or catalog");
        var out = new LinkedHashMap<String,Object>();
        out.put("product", entry.get("product").getAsInt());
        out.put("vtor", base);
        out.put("reset", reset);
        out.put("ram_start", ram);
        out.put("ram_end", limit);
        out.put("flash_source", source);
        out.put("copied_bytes", copy);
        out.put("end_exclusive", source + copy);
        out.put("extent_from_reset", extent);
        out.put("prefix_from_reset", inferred);
        out.put("decoded", new ArrayList<>(decoded));
        mem.removeBlock(block, monitor);
        return out;
    }

    public void run() throws Exception {
        check(currentProgram.getLanguageID().toString().equals("ARM:LE:32:Cortex"), "Need Cortex");
        Path dir = Path.of(getScriptArgs()[0]);
        String sha = currentProgram.getExecutableSHA256().toLowerCase(Locale.ROOT);
        String version = null;
        var history = JsonParser.parseString(Files.readString(dir.resolve("../../stock-history.json")));
        for (var row : history.getAsJsonObject().getAsJsonArray("releases")) {
            var item = row.getAsJsonObject();
            if (sha.equals(item.get("zip_sha256").getAsString())) version = item.get("version").getAsString();
        }
        check(version != null, "Expected pinned release");
        var catalog = JsonParser.parseString(Files.readString(dir.resolve(version + ".json"))).getAsJsonObject();
        check(sha.equals(catalog.get("zip_sha256").getAsString()), "Mismatched catalog");
        raw = new byte[catalog.get("archive_bytes").getAsInt()];
        check(currentProgram.getMemory().getBytes(toAddr(0), raw) == raw.length, "Incomplete import");
        le = ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN);
        decoder = new PseudoDisassembler(currentProgram);
        var results = new ArrayList<Map<String,Object>>();
        for (var item : catalog.getAsJsonArray("entries")) {
            if (item.getAsJsonObject().has("product")) results.add(inspect(item.getAsJsonObject()));
        }
        check(results.size() == 3, "Missing model");
        var report = Map.of("version", version, "zip_sha256", sha, "entries", results);
        Files.writeString(dir.resolve(version + "-reset.json"),
            new GsonBuilder().setPrettyPrinting().create().toJson(report));
        println("Verified startup extent " + version + " " + sha);
    }
}
