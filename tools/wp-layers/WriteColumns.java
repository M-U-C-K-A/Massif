package org.pepsoft.worldpainter.layers.plants;

import org.jnbt.*;
import org.pepsoft.minecraft.RegionFile;
import org.pepsoft.worldpainter.*;

import java.io.*;
import java.util.*;
import java.util.zip.GZIPOutputStream;

/**
 * Writes the blocks around the land of the first tile of a WorldPainter
 * export, for a test to compare with:
 *
 *   WriteColumns <in.world> <export folder> <out.txt.gz>
 *
 * The states on a line each, a blank line, then a line a column: the height
 * of the land's top block, a space, and a letter a block from three under it
 * to two over it, its place among the states.
 */
public class WriteColumns {
    public static void main(String[] args) throws Exception {
        Class.forName("org.pepsoft.worldpainter.DefaultPlugin");
        Configuration.setInstance(new Configuration());
        org.pepsoft.worldpainter.plugins.WPPluginManager.initialise(UUID.randomUUID(), WPContext.INSTANCE);
        WorldIO io = new WorldIO();
        try (InputStream in = new BufferedInputStream(new FileInputStream(args[0]))) {
            io.load(in);
        }
        Dimension dim = io.getWorld().getDimensions().iterator().next();
        List<String[]> columns = new ArrayList<>();
        List<Integer> tops = new ArrayList<>();
        TreeSet<String> states = new TreeSet<>();
        try (RegionFile region = new RegionFile(new File(args[1], "region/r.0.0.mca"), true)) {
            Map<Integer, Map<Integer, CompoundTag>> chunks = new HashMap<>();
            for (int i = 0; i < 128 * 128; i++) {
                int x = i % 128, z = i / 128, top = dim.getIntHeightAt(x, z), key = (x >> 4) + 8 * (z >> 4);
                Map<Integer, CompoundTag> chunk = chunks.get(key);
                if (chunk == null) {
                    chunk = new HashMap<>();
                    try (NBTInputStream in = new NBTInputStream(region.getChunkDataInputStream(x >> 4, z >> 4))) {
                        for (Tag t : ((ListTag<?>) ((CompoundTag) in.readTag()).getTag("sections")).getValue()) {
                            CompoundTag s = (CompoundTag) t;
                            Tag y = s.getTag("Y");
                            CompoundTag blocks = (CompoundTag) s.getTag("block_states");
                            if (blocks != null) {
                                chunk.put(y instanceof ByteTag ? ((ByteTag) y).getValue() : ((IntTag) y).getValue(), blocks);
                            }
                        }
                    }
                    chunks.put(key, chunk);
                }
                String[] column = new String[6];
                for (int k = 0; k < column.length; k++) {
                    column[k] = state(chunk.get((top - 3 + k) >> 4), x, top - 3 + k, z);
                    states.add(column[k]);
                }
                columns.add(column);
                tops.add(top);
            }
        }
        List<String> order = new ArrayList<>(states);
        try (Writer out = new OutputStreamWriter(new GZIPOutputStream(new FileOutputStream(args[2])), "UTF-8")) {
            out.write(String.join("\n", order) + "\n\n");
            for (int i = 0; i < columns.size(); i++) {
                out.write(tops.get(i) + " ");
                for (String s : columns.get(i)) {
                    out.write((char) ('0' + order.indexOf(s)));
                }
                out.write('\n');
            }
        }
        System.out.println(order.size() + " states");
    }

    private static String state(CompoundTag section, int x, int y, int z) {
        if (section == null) {
            return "minecraft:air";
        }
        List<?> palette = ((ListTag<?>) section.getTag("palette")).getValue();
        LongArrayTag data = (LongArrayTag) section.getTag("data");
        int k = 0;
        if (data != null && palette.size() > 1) {
            int bits = Math.max(4, 32 - Integer.numberOfLeadingZeros(palette.size() - 1)), i = (y & 15) << 8 | (z & 15) << 4 | x & 15, each = 64 / bits;
            k = (int) (data.getValue()[i / each] >>> i % each * bits & (1L << bits) - 1);
        }
        CompoundTag entry = (CompoundTag) palette.get(k);
        String name = ((StringTag) entry.getTag("Name")).getValue();
        CompoundTag properties = (CompoundTag) entry.getTag("Properties");
        TreeSet<String> props = new TreeSet<>();
        if (properties != null) {
            for (Map.Entry<String, Tag> p : properties.getValue().entrySet()) {
                props.add(p.getKey() + "=" + ((StringTag) p.getValue()).getValue());
            }
        }
        return props.isEmpty() || name.equals("minecraft:water") && props.equals(Collections.singleton("level=0")) ? name : name + "[" + String.join(",", props) + "]";
    }
}
