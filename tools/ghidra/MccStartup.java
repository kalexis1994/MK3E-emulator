// Host UI observations for the single MCC executable pinned in MccStatus.
// All addresses stay local to the Ghidra import. No updater execution or device access.
import ghidra.app.util.PseudoDisassembler;
import ghidra.app.util.PseudoInstruction;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Program;
import ghidra.program.model.mem.Memory;
import ghidra.util.task.TaskMonitor;
import java.nio.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

final class MccStartup {
    private final Memory mem;
    private final Address base;
    private final NavigableMap<Long, Long> ranges;
    private final Map<String,List<Long>> sites;
    private final TaskMonitor monitor;
    private final PseudoDisassembler decoder;

    MccStartup(Program program, NavigableMap<Long, Long> ranges,
               Map<String,List<Long>> sites, TaskMonitor monitor) {
        this.mem = program.getMemory();
        this.base = program.getImageBase();
        this.ranges = ranges;
        this.sites = sites;
        this.monitor = monitor;
        decoder = new PseudoDisassembler(program);
    }

    private static void require(boolean ok, String what) {
        if (!ok) throw new IllegalStateException(what);
    }

    private long site(String label) {
        var hits = sites.get(label);
        require(hits != null && hits.size() == 1, "Ambiguous UI label " + label);
        return hits.get(0);
    }

    private long owner(long pc) {
        var range = ranges.floorEntry(pc);
        require(range != null && pc < range.getValue(), "Unmapped UI instruction");
        return range.getKey();
    }

    private List<Address> find(String section, byte[] pattern) throws Exception {
        var block = mem.getBlock(section);
        var result = new ArrayList<Address>();
        var p = block.getStart();
        while (p.compareTo(block.getEnd()) <= 0) {
            monitor.checkCancelled();
            var a = mem.findBytes(p, block.getEnd(), pattern, null, true, monitor);
            if (a == null) break;
            result.add(a);
            p = a.add(1);
        }
        return result;
    }

    // MSVC x64 RTTI. Check both the type descriptor and the self-relative locator.
    private Address table(String name) throws Exception {
        var types = find(".data", (".?AV" + name + "@mcc@@\0").getBytes(StandardCharsets.US_ASCII));
        require(types.size() == 1, "Missing RTTI " + name);
        int type = Math.toIntExact(types.get(0).subtract(base) - 16);
        var tables = new ArrayList<Address>();
        for (var field : find(".rdata", ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(type).array())) {
            var loc = field.subtract(12);
            if (mem.getInt(loc) != 1 || mem.getInt(loc.add(4)) != 0 ||
                mem.getInt(loc.add(20)) != loc.subtract(base)) continue;
            var pointer = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putLong(loc.getOffset()).array();
            for (var ref : find(".rdata", pointer)) tables.add(ref.add(8));
        }
        require(tables.size() == 1, "Ambiguous primary table " + name);
        return tables.get(0);
    }

    private long method(Address table, int slot) throws Exception {
        long fn = mem.getLong(table.add(slot * 8L)) - base.getOffset();
        require(ranges.containsKey(fn), "Missing runtime range for UI method");
        return fn;
    }

    // Decode just the selected Windows runtime ranges. Model calls as returning
    // and ignore exception edges. This is intraprocedural reachability only.
    private final class Routine {
        final TreeMap<Long,PseudoInstruction> code = new TreeMap<>();
        final Map<Long,List<Long>> calls = new HashMap<>();
        final long entry;
        Routine(long start) throws Exception {
            entry = start;
            require(ranges.containsKey(start), "Missing host routine");
            long end = ranges.get(start);
            var queue = new ArrayDeque<Long>();
            queue.add(start);
            while (!queue.isEmpty()) {
                monitor.checkCancelled();
                long pc = queue.remove();
                if (pc < start || pc >= end || code.containsKey(pc)) continue;
                var ins = decoder.disassemble(base.add(pc));
                require(ins != null && pc + ins.getLength() <= end, "Undecodable UI instruction");
                code.put(pc, ins);
                if (ins.getFlowType().isCall() && ins.getAddress(0) != null) {
                    long dest = ins.getAddress(0).subtract(base);
                    calls.computeIfAbsent(dest, ignored -> new ArrayList<>()).add(pc);
                }
                queue.addAll(next(ins));
            }
        }
        List<Long> next(PseudoInstruction ins) {
            var edges = new ArrayList<Long>();
            if (ins.getFallThrough() != null) edges.add(ins.getFallThrough().subtract(base));
            if (ins.getFlowType().isJump())
                for (var a : ins.getFlows()) edges.add(a.subtract(base));
            return edges;
        }
        boolean reaches(long from, long to) {
            return reachesExcluding(from, to, Set.of());
        }
        boolean reachesExcluding(long from, long to, Collection<Long> excluded) {
            var queue = new ArrayDeque<Long>();
            var seen = new HashSet<Long>();
            queue.add(from);
            while (!queue.isEmpty()) {
                long pc = queue.remove();
                if (!seen.add(pc) || excluded.contains(pc) || !code.containsKey(pc)) continue;
                if (pc == to) return true;
                queue.addAll(next(code.get(pc)));
            }
            return false;
        }
        long callTo(long target) {
            var values = calls.get(target);
            require(values != null && values.size() == 1, "Missing unique direct UI call");
            return values.get(0);
        }
        // These are regression checks on the pinned Windows build, not a
        // compiler-independent inference of class layout or source variables.
        long instruction(String text) {
            var hits = code.entrySet().stream()
                .filter(e -> e.getValue().toString().equals(text)).toList();
            require(hits.size() == 1, "Unexpected host UI instruction count for " + text);
            return hits.get(0).getKey();
        }
        void path(long... points) {
            for (int i = 1; i < points.length; i++)
                require(reaches(points[i - 1], points[i]), "Missing host UI path");
        }
        void checkConditionalWait(long call, long message) {
            long test = instruction("CMP byte ptr [RSI + 0x138],0x0");
            long counter = instruction("MOV EBX,0xb4");
            var branch = code.higherEntry(test).getValue();
            require(branch.getMnemonicString().equals("JZ") || branch.getMnemonicString().equals("JE"),
                "Unexpected message condition");
            long skip = branch.getAddress(0).subtract(base);
            require(code.containsKey(skip) && !reaches(skip, message) && !reaches(skip, counter),
                "Unexpected connection to the optional wait");
            path(call, test, message, counter);
            // An unrelated reference-count decrement is on the error path.
            long loops = code.entrySet().stream()
                .filter(e -> e.getValue().toString().equals("DEC EBX") && reaches(counter, e.getKey()))
                .filter(e -> next(e.getValue()).stream().anyMatch(pc -> reaches(pc, e.getKey())))
                .count();
            require(loops == 1, "Expected one host notification loop");
        }
        List<Long> references(Address target) throws Exception {
            var hits = new ArrayList<Long>();
            for (var item : code.entrySet()) {
                var ins = item.getValue();
                if (!ins.getMnemonicString().equalsIgnoreCase("LEA") || ins.getLength() != 7) continue;
                var p = ins.getAddress();
                if ((mem.getByte(p.add(2)) & 0xc7) == 5 && p.add(7L + mem.getInt(p.add(3))).equals(target))
                    hits.add(item.getKey());
            }
            return hits;
        }
        long literal(String text) throws Exception {
            var hits = new ArrayList<Long>();
            for (var a : find(".rdata", (text + "\0").getBytes(StandardCharsets.US_ASCII))) hits.addAll(references(a));
            require(hits.size() == 1, "Missing UI literal " + text);
            return hits.get(0);
        }
    }

    Map<String,Object> inspect() throws Exception {
        var result = new LinkedHashMap<String,Object>();
        long check = site("Checking upgrade success...");
        long reboot = site("The unit has not been reboot.");
        var updater = table("MFreakFWUpdater");
        var manager = table("MFreakDevManager");
        require(method(updater, 4) == owner(check), "Unexpected check owner");
        require(method(table("MBruteFWUpdater"), 6) == owner(reboot), "Unexpected reboot owner");
        result.put("check_message_owner", "MFreakFWUpdater");
        result.put("reboot_required_message_owner", "MBruteFWUpdater");

        long unknown = site("Invalid info.json in firmware package. Image productid unknown.");
        var manifest = new Routine(owner(unknown));
        long invalid = site("Invalid Firmware File");
        require(owner(invalid) == manifest.entry, "Unexpected file diagnostic owner");
        result.put("file_diagnostic_paths", Map.of(
            "unknown_product_to_invalid_file", manifest.reaches(unknown, invalid),
            "invalid_file_to_unknown_product", manifest.reaches(invalid, unknown),
            "invalid_file_reachable", manifest.reaches(manifest.entry, invalid),
            "unknown_product_referenced_on_all_decoded_invalid_file_paths",
                manifest.reaches(manifest.entry, invalid) &&
                !manifest.reachesExcluding(manifest.entry, invalid, Set.of(unknown))));
        var fields = new LinkedHashMap<String,Integer>();
        var requiredOnErrorPath = new LinkedHashMap<String,Boolean>();
        for (var key : List.of("info.json", "version_number", "date", "method",
                               "vendorid", "images", "image_num", "file_name", "productid")) {
            var hits = new HashSet<Long>();
            for (var addr : find(".rdata", (key + "\0").getBytes(StandardCharsets.US_ASCII)))
                hits.addAll(manifest.references(addr));
            fields.put(key, hits.size());
            if (!hits.isEmpty()) requiredOnErrorPath.put(key,
                manifest.reaches(manifest.entry, unknown) &&
                !manifest.reachesExcluding(manifest.entry, unknown, hits));
        }
        result.put("manifest_message_routine_key_references", fields);
        result.put("key_references_on_all_decoded_unknown_product_paths", requiredOnErrorPath);
        result.put("manifest_message_reachable_in_routine", manifest.reaches(manifest.entry, unknown));

        var ui = new Routine(owner(site("Firmware Update Success")));
        long revision = ui.callTo(owner(site("Could not get firmware revision.")));
        long burn = ui.callTo(owner(site("Beginning firmware burn...")));
        result.put("revision_call_can_reach_burn_call", ui.reaches(revision, burn));
        result.put("burn_return_can_reach_revision_call", ui.reaches(burn, revision));
        result.put("burn_return_can_reach_success_title", ui.reaches(burn, site("Firmware Update Success")));
        var managerFactories = new ArrayList<Routine>();
        for (long fn : ui.calls.keySet()) {
            if (!ranges.containsKey(fn) || ranges.get(fn) - fn < 256) continue;
            var candidate = new Routine(fn);
            if (!candidate.references(manager).isEmpty()) managerFactories.add(candidate);
        }
        require(managerFactories.size() == 1, "Missing updater manager dispatch");
        var factory = managerFactories.get(0);
        require(factory.reaches(factory.literal("mfreak"), factory.references(manager).get(0)),
                "Missing mfreak UI dispatch");
        result.put("manager", "MFreakDevManager");
        var create = new Routine(method(manager, 1));
        var constructors = new ArrayList<Routine>();
        for (long fn : create.calls.keySet()) {
            if (!ranges.containsKey(fn) || ranges.get(fn) - fn < 128) continue;
            var candidate = new Routine(fn);
            if (!candidate.references(updater).isEmpty()) constructors.add(candidate);
        }
        require(constructors.size() == 1, "Missing updater constructor");
        var init = constructors.get(0);
        var modelNames = List.of("MicroFreak", "microfreak");
        for (String name : modelNames)
            create.path(create.instruction("XOR SIL,SIL"), create.literal(name), create.instruction("MOV SIL,0x1"),
                        create.instruction("MOVZX R8D,SIL"), create.callTo(init.entry));
        init.path(init.instruction("MOVZX ESI,R8B"), init.instruction("MOV byte ptr [R14 + 0x138],SIL"));
        result.put("model_literals_before_construction", modelNames);

        var wait = new Routine(owner(check));
        var dfu = new ArrayList<Routine>();
        for (long fn : wait.calls.keySet()) {
            if (!ranges.containsKey(fn) || ranges.get(fn) - fn < 256) continue;
            var candidate = new Routine(fn);
            if (candidate.calls.containsKey(owner(site("DFUUpdater Init with PID ")))) dfu.add(candidate);
        }
        require(dfu.size() == 1, "DFU dispatch unavailable");
        long dfuCall = wait.callTo(dfu.get(0).entry);
        var manifestCalls = new LinkedHashMap<String,Boolean>();
        for (var caller : Map.of("ui", ui, "manager", create, "shared_updater", wait,
                "dfu_dispatch", dfu.get(0)).entrySet()) {
            manifestCalls.put(caller.getKey(), caller.getValue().calls.containsKey(manifest.entry));
        }
        result.put("direct_calls_to_manifest_message_routine", manifestCalls);
        var dispatch = dfu.get(0);
        var parseCalls = dispatch.calls.get(manifest.entry);
        var initCalls = dispatch.calls.get(owner(site("DFUUpdater Init with PID ")));
        require(parseCalls != null && !parseCalls.isEmpty(), "Missing manifest reference");
        result.put("manifest_reference_on_all_decoded_init_paths",
            !initCalls.isEmpty() && initCalls.stream().allMatch(i -> dispatch.reaches(dispatch.entry, i) &&
                !dispatch.reachesExcluding(dispatch.entry, i, parseCalls)));
        var fileMessages = new LinkedHashMap<String,Object>();
        for (String msg : List.of("Invalid Firmware File", "Firmware files must fit this format: ")) {
            var refs = sites.getOrDefault(msg, List.of());
            var regions = new TreeSet<String>();
            for (long ref : refs) {
                long fn = owner(ref);
                regions.add(fn == manifest.entry ? "manifest" : fn == ui.entry ? "update_ui" :
                    fn == dispatch.entry ? "dispatch" : fn == wait.entry ? "shared_updater" : "other");
            }
            fileMessages.put(msg.strip(), Map.of("references", refs.size(), "owners", regions));
        }
        result.put("host_file_messages", fileMessages);
        result.put("manifest_call_can_precede_dfu_init", parseCalls.stream().anyMatch(
            p -> initCalls.stream().anyMatch(i -> dispatch.reaches(p, i))));
        result.put("dfu_init_can_precede_manifest_call", initCalls.stream().anyMatch(
            i -> parseCalls.stream().anyMatch(p -> dispatch.reaches(i, p))));
        var messages = new LinkedHashMap<String,Object>();
        for (var message : List.of("Firmware file not found.", "Failed to enter DFU mode for device.",
                "Failed to load firmware file into device memory.", "Failed to start firmware ",
                "DFU Status is OK. The device may have been disconected.")) {
            long ref = site(message);
            messages.put(message, Map.of(
                "in_dispatch_range", owner(ref) == dispatch.entry,
                "direct_call_to_message_owner", dispatch.calls.containsKey(owner(ref))));
        }
        result.put("dispatch_message_attribution", messages);
        wait.checkConditionalWait(dfuCall, check);
        result.put("conditional_host_wait", true);
        result.put("initial_wait_counter", 180);
        result.put("model_value_observed_at_runtime", false);
        result.put("keyboard_loader_acceptance", "unknown");
        result.put("dfu_dispatch_can_reach_check_message", wait.reaches(dfuCall, check));
        result.put("check_routine_directly_calls_revision_routine", wait.calls.containsKey(owner(site("Could not get firmware revision."))));
        result.put("scope", "Static host UI only. Calls may return, indirect targets and exception paths are unresolved. No loader acceptance or live startup inferred.");
        return result;
    }
}
