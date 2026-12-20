// Map only the reference packages verified by stock_history.py, in file coordinates.
//@category RackForge
import com.google.gson.*;
import ghidra.app.script.GhidraScript;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

public class Kle3Catalog extends GhidraScript {
    private byte[] raw;
    private ByteBuffer le;
    private final Gson gson = new GsonBuilder().setPrettyPrinting().create();

    private static void check(boolean ok, String what) {
        if (!ok) throw new IllegalStateException(what);
    }
    private int u16(int at) { return Short.toUnsignedInt(le.getShort(at)); }
    private int word(int at) { return le.getInt(at); }
    private String name(int at, int size) {
        return new String(raw, at, size, StandardCharsets.UTF_8);
    }
    private String digest(int start, int end) throws Exception {
        var hash = MessageDigest.getInstance("SHA-256");
        hash.update(raw, start, end - start);
        return HexFormat.of().formatHex(hash.digest());
    }
    private void mark(int at, String label, String note) throws Exception {
        createLabel(toAddr(at), label, true);
        setPreComment(toAddr(at), note);
        createBookmark(toAddr(at), "KLE3", label + "  " + note);
    }

    // Restrict each descriptor search to one application, excluding the container.
    private List<Integer> matches(int start, int end, byte[] bytes) {
        check(bytes.length > 0, "Empty descriptor");
        var hits = new ArrayList<Integer>();
        for (int at = start; at <= end - bytes.length; at++) {
            if (raw[at] == bytes[0] && Arrays.equals(raw, at, at + bytes.length, bytes, 0, bytes.length))
                hits.add(at);
        }
        return hits;
    }
    private byte[] descriptor(JsonObject fixture, String field, int size) {
        var data = gson.fromJson(fixture.get(field), byte[].class);
        check(data.length == size, "Snapshot size " + field);
        return data;
    }

    // Search every byte within the entry. Neither the observed member prefix
    // size nor its length field participates in the vector-table search.
    private int locateVectors(int start, int end, Map<String,Object> entry) throws Exception {
        final int base = 0x08007800, tableBytes = 48 * 4;
        int candidates = 0, stacks = 0, selected = -1;
        for (int at = start; at <= end - tableBytes; at++) {
            if (word(at) != 0x20024000) continue;
            stacks++;
            boolean valid = true;
            for (int slot = 1; slot < 48; slot++) {
                int value = word(at + 4 * slot);
                if (slot > 3 && value == 0) continue;
                int target = value & ~1;
                if ((value & 1) == 0 || target < base + tableBytes || target >= base + (end - at)) {
                    valid = false;
                    break;
                }
            }
            if (valid) {
                candidates++;
                selected = at;
            }
        }
        check(candidates == 1, "Expected one stock vector table");
        entry.put("stack_candidates", stacks);
        entry.put("vector_table_candidates", candidates);
        entry.put("prefix_bytes_from_vectors", selected - start);
        check(selected - start >= 20 && word(start + 12) == base &&
              word(start + 6) == end - selected, "Vector search disagrees with member fields");
        entry.put("length_matches_vector_extent", true);
        return selected;
    }

    @Override public void run() throws Exception {
        Path lab = Path.of(getScriptArgs()[0]);
        Path output = Path.of(getScriptArgs()[1]);
        var history = JsonParser.parseString(Files.readString(lab.resolve("out/stock-history.json")));
        var normal = JsonParser.parseString(Files.readString(lab.resolve("tests/fixtures/physical-usb.json"))).getAsJsonObject();
        var update = JsonParser.parseString(Files.readString(lab.resolve("tests/fixtures/physical-update-usb.json"))).getAsJsonObject();
        byte[] cfg = descriptor(normal, "configuration", 215);
        byte[] dev = descriptor(normal, "device", 18);
        byte[] updateCfg = descriptor(update, "configuration", 27);
        byte[] updateDev = descriptor(update, "device", 18);

        check(currentProgram.getLanguageID().toString().equals("DATA:LE:64:default"), "Expected data import");
        var mem = currentProgram.getMemory();
        check(mem.getNumAddresses() <= 1048576 && mem.getBlocks().length == 1, "Expected single archive");
        raw = new byte[(int)mem.getNumAddresses()];
        check(mem.getBytes(toAddr(0), raw) == raw.length, "Incomplete file");
        le = ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN);
        String sha = digest(0, raw.length);
        JsonObject ref = null;
        for (var row : history.getAsJsonObject().getAsJsonArray("releases")) {
            if (sha.equals(row.getAsJsonObject().get("zip_sha256").getAsString())) ref = row.getAsJsonObject();
        }
        check(ref != null && sha.equalsIgnoreCase(currentProgram.getExecutableSHA256()), "Unknown reference");
        String version = ref.get("version").getAsString();

        // Account for every byte, including both sets of filenames and all ZIP metadata.
        int eocd = raw.length - 22;
        check(word(eocd) == 0x06054b50 && word(eocd + 4) == 0 && u16(eocd + 20) == 0 &&
              u16(eocd + 8) == 4 && u16(eocd + 10) == 4, "Unexpected ZIP ending");
        int directory = word(eocd + 16);
        check(directory + word(eocd + 12) == eocd, "Directory extent");
        mark(eocd, "ZipEnd", "End of central directory with no comment");
        int local = 0, central = directory;
        var products = new HashMap<String,Integer>();
        var entries = new ArrayList<Map<String,Object>>();
        for (int i = 0; i < 4; i++) {
            monitor.checkCancelled();
            check(word(central) == 0x02014b50 && word(central + 42) == local &&
                  word(local) == 0x04034b50, "Unexpected entry offset");
            int n = u16(central + 28);
            String file = name(central + 46, n);
            check(u16(local + 26) == n && name(local + 30, n).equals(file), "Filename mismatch");
            check(word(central + 30) == 0 && u16(local + 28) == 0 &&
                  word(central + 8) == 0 && word(local + 6) == 0, "Extras, flags or compression");
            int size = word(local + 22);
            check(size == word(local + 18) && size == word(central + 20) && size == word(central + 24)
                  && word(local + 14) == word(central + 16), "Entry metadata");
            int start = local + 30 + n, end = start + size;
            check(size > 0 && end > start && end <= directory, "Entry size");
            mark(local, "ZipLocal_" + i, file);
            mark(central, "ZipDirectory_" + i, file);
            var entry = new LinkedHashMap<String,Object>();
            entries.add(entry);
            entry.put("file", file);
            entry.put("local", local);
            entry.put("data", start);
            entry.put("end_exclusive", end);
            entry.put("central", central);
            if (i == 0) {
                check(file.equals("info.json"), "Expected manifest");
                var manifest = JsonParser.parseString(name(start, size)).getAsJsonObject();
                check(version.equals(manifest.get("version_number").getAsString()), "Version");
                for (var image : manifest.getAsJsonArray("images")) {
                    var item = image.getAsJsonObject();
                    products.put(item.get("file_name").getAsString(), item.get("productid").getAsInt());
                }
                mark(start, "Manifest", "Official reference " + version);
            } else {
                int pid = products.remove(file);
                int app = locateVectors(start, end, entry);
                check(u16(start + 2) == pid &&
                      digest(app, end).equals(ref.get("application_sha256").getAsString()), "Member mismatch");
                mark(start, "Member_" + pid, "Product ID " + pid + " from manifest");
                mark(start + 6, "ApplicationLength_" + pid, "Matches extent from unique vector table to member end");
                // Preserve both bytes. The sample alone does not define a field width.
                var pair = Arrays.copyOfRange(raw, start + 10, start + 12);
                String pairHex = HexFormat.of().formatHex(pair);
                mark(start + 10, "Opaque0A_" + pid, "Observed bytes " + pairHex + ". Width and purpose unknown.");
                mark(start + 11, "Opaque0B_" + pid, "Byte at +0x0B, possibly part of the previous field.");
                var literals = matches(app, end, pair);
                entry.put("header_0a_0b", Map.of(
                    "bytes_hex", pairHex,
                    "as_u16_le", u16(start + 10),
                    "application_matches", literals.size(),
                    "halfword_aligned_matches", literals.stream().filter(p -> (p - app) % 2 == 0).count()));
                mark(start + 12, "ApplicationBase_" + pid, "Reference base for stock vector addresses");
                mark(start + 16, "DeclaredLimit_" + pid, "Constant across the catalog. Erase semantics unknown.");
                mark(app, "Vectors_" + pid, String.format("Application base 0x%08X", word(start + 12)));
                int reset = app + (word(app + 4) & ~1) - word(start + 12);
                mark(reset, "ResetTarget_" + pid, "Reset target mapped into the stored ZIP entry");
                entry.put("reset_file_offset", reset);
                entry.put("product", pid);
                entry.put("application", app);
                if (pid == 652) {
                    check(file.equals(ref.get("member_61").getAsString()), "61-key selection");
                    var configs = matches(app, end, cfg);
                    var prefixes = matches(app, end, Arrays.copyOf(dev, 12));
                    check(configs.size() == 1 && prefixes.size() == 1, "Ambiguous USB data");
                    int device = prefixes.get(0);
                    check(device + dev.length <= end && Arrays.equals(raw, device + 14, device + 18, dev, 14, 18),
                          "Unexpected device descriptor");
                    mark(configs.get(0), "NormalConfig61", "Exact 215-byte normal configuration");
                    mark(device, "Device61", String.format("Device descriptor, bcdDevice 0x%04X", u16(device + 12)));
                    entry.put("normal_configuration", configs.get(0));
                    entry.put("device", device);
                    entry.put("bcdDevice", String.format("0x%04X", u16(device + 12)));
                    entry.put("normal_device_exact", matches(app, end, dev).size());
                    entry.put("update_device_exact", matches(app, end, updateDev).size());
                    entry.put("update_configuration_exact", matches(app, end, updateCfg).size());
                }
            }
            local = end;
            central += 46 + n;
        }
        check(local == directory && central == eocd && products.isEmpty(), "Unaccounted bytes or entries");
        var report = new LinkedHashMap<String,Object>();
        report.put("version", version);
        report.put("zip_sha256", sha);
        report.put("archive_bytes", raw.length);
        report.put("entries", entries);
        report.put("directory", directory);
        report.put("zip_end_record", eocd);
        report.put("unassigned_container_bytes", 0);
        report.put("scope", "File offsets in pinned ZIPs. Exact descriptor matches only. Loader acceptance unknown.");
        Files.writeString(output.resolve(version + ".json"), gson.toJson(report));
        println("Mapped reference " + version + " " + sha);
    }
}
