// Decode the lab probes and the 61-key reference, without executing them.
//@category RackForge
import com.google.gson.GsonBuilder;
import ghidra.app.script.GhidraScript;
import ghidra.app.util.*;
import java.io.ByteArrayInputStream;
import java.math.BigInteger;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

public class ResetComparison extends GhidraScript {
    private static final int BASE = 0x08007800;
    private static final String ZIP = "c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93";
    private static final String ELF = "fb4e83e5ab1a77b0fe40e9cf4402688a7b7b0f8554de8118329514954ff67022";
    private static final String CANDIDATE = "3db92223936caf2df7c8ce092d9382f7b15deecda7f9ad72af4e65d43d7c1c11";
    private PseudoDisassembler decoder;
    private final List<String> instructions = new ArrayList<>();
    private static void check(boolean ok, String what) {
        if (!ok) throw new IllegalStateException(what);
    }
    private int word(int addr) throws Exception {
        return currentProgram.getMemory().getInt(toAddr(addr));
    }
    private PseudoInstruction thumb(int pc) throws Exception {
        var ctx = new PseudoDisassemblerContext(currentProgram.getProgramContext());
        ctx.flowStart(toAddr(pc));
        ctx.setValue(currentProgram.getRegister("TMode"), BigInteger.ONE);
        var ins = decoder.disassemble(toAddr(pc), ctx, false);
        check(ins != null, "Invalid Thumb at " + Integer.toHexString(pc));
        instructions.add(String.format("%08x %s", pc, ins));
        return ins;
    }
    private int literal(int pc, int register) throws Exception {
        int op = Short.toUnsignedInt(currentProgram.getMemory().getShort(toAddr(pc)));
        check((op >>> 8) == 0x48 + register, "Unexpected literal load");
        return word(((pc + 4) & ~3) + 4 * (op & 255));
    }
    private int direct(int pc) throws Exception {
        var ins = thumb(pc);
        check(ins.getFlowType().isCall() && ins.getFlows().length == 1, "Missing direct call");
        return Math.toIntExact(ins.getFlows()[0].getOffset());
    }
    public void run() throws Exception {
        String sha = currentProgram.getExecutableSHA256().toLowerCase(Locale.ROOT);
        boolean stock = ZIP.equals(sha);
        boolean candidate = CANDIDATE.equals(sha);
        check(stock || ELF.equals(sha) || candidate, "Expected pinned reference or diagnostic");
        check(currentProgram.getLanguageID().toString().equals("ARM:LE:32:Cortex"), "Wrong language");
        var memory = currentProgram.getMemory();
        if (stock) {
            // ZIP offsets established by Kle3Catalog. Check the extracted application separately.
            byte[] app = new byte[193348];
            check(memory.getBytes(toAddr(194242), app) == app.length, "Missing stock image");
            String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(app));
            check(hash.equals("c083043225fb6bd7fb4db5bf160b740bf8da7618781d892bbb41ecd41d4927f9"), "Wrong member");
            memory.createInitializedBlock("Application61", toAddr(BASE),
                new ByteArrayInputStream(app), app.length, monitor, false).setExecute(true);
        }
        decoder = new PseudoDisassembler(currentProgram);
        var result = new LinkedHashMap<String,Object>();
        int vector = word(BASE + 4), pc = vector & ~1;
        check((vector & 1) == 1 && memory.getBlock(toAddr(pc)).isExecute(), "Invalid entry");
        result.put("input_sha256", sha);
        result.put("stack", word(BASE));
        result.put("reset_vector", vector);
        result.put("usb_vector", word(BASE + 24 * 4));
        int copy, lo, hi, bss, zeroEnd, entry, vtor;
        int scb = 0;
        for (int i = pc; i < pc + (stock ? 46 : 72); ) {
            if (stock && i == pc + 4) {
                scb = direct(i);
                i += 4;
            } else i += thumb(i).getLength();
        }
        if (stock) {
            for (int i = scb; i < scb + 8; i+=2) thumb(i);
            check(literal(scb, 3) == 0xe000ed00, "Unexpected SCB");
            vtor = literal(scb + 2, 2);
            lo = literal(pc + 8, 0);
            hi = literal(pc + 10, 1);
            copy = literal(pc + 12, 2);
            bss = literal(pc + 30, 2);
            zeroEnd = literal(pc + 32, 4);
            entry = direct(pc + 46);
        } else {
            check(literal(pc + 2, 0) == word(BASE) && literal(pc + 18, 0) == 0xe000ed08, "MSP or VTOR");
            vtor = literal(pc + 20, 1);
            copy = literal(pc + 32, 0);
            lo = literal(pc + 34, 1);
            hi = literal(pc + 36, 2);
            bss = literal(pc + 52, 1);
            zeroEnd = literal(pc + 54, 2);
            int target = literal(pc + 68, 0);
            check((target & 1) == 1, "Invalid Rust entry");
            entry = target & ~1;
        }
        check(vtor == BASE && lo == 0x20000004 && lo < hi && hi <= bss && bss < zeroEnd &&
              zeroEnd < word(BASE) && copy + (hi-lo) == BASE + (stock ? 193348 : candidate ? 12068 : 12052), "Unexpected layout");
        thumb(entry);
        result.put("vtor", vtor);
        result.put("data_load", copy);
        result.put("data_start", lo);
        result.put("data_end", hi);
        result.put("bss_start", bss);
        result.put("bss_end", zeroEnd);
        result.put("checkpoint", entry);
        result.put("decoded", instructions);
        String name = stock ? "stock" : candidate ? "candidate" : "trial";
        Files.writeString(Path.of(getScriptArgs()[0], name + "-startup.json"),
            new GsonBuilder().setPrettyPrinting().create().toJson(result));
        println("Compared reset " + name + " " + sha);
    }
}
