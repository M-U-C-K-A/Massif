package org.pepsoft.worldpainter.layers.plants;

import org.pepsoft.util.WPCustomObjectInputStream;
import org.pepsoft.util.plugins.PluginManager;
import org.pepsoft.worldpainter.*;
import org.pepsoft.worldpainter.layers.Layer;
import org.pepsoft.worldpainter.objects.AbstractObject;

import java.awt.Point;
import java.io.*;
import java.lang.reflect.Field;
import java.util.*;
import java.util.zip.GZIPInputStream;

/**
 * Cuts a few tiles out of a WorldPainter world too large to hold in memory,
 * into a small world both WorldPainter and Massif then export:
 *
 *   CutWorld <in.world> stats <out.tsv>
 *   CutWorld <in.world> <x1> <y1> <x2> <y2> <out.world>
 *
 * The first lists each tile with the columns its layers cover; the second
 * keeps the tiles from (x1, y1) to (x2, y2). The tiles left out are emptied
 * as they are read (needs --add-opens java.base/java.io=ALL-UNNAMED).
 */
public class CutWorld {
    public static void main(String[] args) throws Exception {
        Class.forName("org.pepsoft.worldpainter.DefaultPlugin");
        Configuration.setInstance(new Configuration());
        org.pepsoft.worldpainter.plugins.WPPluginManager.initialise(UUID.randomUUID(), WPContext.INSTANCE);
        boolean stats = args[1].equals("stats");
        int[] r = stats ? null : new int[] {Integer.parseInt(args[1]), Integer.parseInt(args[2]), Integer.parseInt(args[3]), Integer.parseInt(args[4])};
        World2 world;
        PrintWriter out = stats ? new PrintWriter(args[2]) : null;
        try (Cutter in = new Cutter(new GZIPInputStream(new BufferedInputStream(new FileInputStream(args[0]), 1 << 20), 1 << 16), r, out)) {
            Object object = in.readObject();
            if (object instanceof Map) {
                System.out.println("metadata " + object);
                object = in.readObject();
            }
            world = (World2) object;
            System.out.println(in.tiles + " tiles read, " + in.kept + " kept");
        }
        if (stats) {
            out.close();
            return;
        }
        for (Dimension dimension : world.getDimensions()) {
            for (Point p : new ArrayList<>(dimension.getTileCoords())) {
                if (dimension.getAnchor().dim != 0 || p.x < r[0] || p.y < r[1] || p.x > r[2] || p.y > r[3]) {
                    dimension.removeTile(p);
                }
            }
            System.out.println(dimension.getName() + ": " + dimension.getTileCount() + " tiles");
        }
        new WorldIO(world).save(new FileOutputStream(args[5]));
    }

    static class Cutter extends WPCustomObjectInputStream {
        final int[] rect;
        final PrintWriter stats;
        final Object handles;
        final Field entries, size;
        final Map<String, Object> shared = new HashMap<>();
        int last, tiles, kept;

        Cutter(InputStream in, int[] rect, PrintWriter stats) throws Exception {
            super(in, PluginManager.getPluginClassLoader(), AbstractObject.class);
            this.rect = rect;
            this.stats = stats;
            Field f = ObjectInputStream.class.getDeclaredField("handles");
            f.setAccessible(true);
            handles = f.get(this);
            entries = handles.getClass().getDeclaredField("entries");
            entries.setAccessible(true);
            size = handles.getClass().getDeclaredField("size");
            size.setAccessible(true);
            enableResolveObject(true);
        }

        @Override
        protected Object resolveObject(Object object) throws IOException {
            object = super.resolveObject(object);
            if (! (object instanceof Tile)) {
                return object;
            }
            try {
                Tile tile = (Tile) object;
                tiles++;
                if (stats != null) {
                    StringBuilder line = new StringBuilder(tile.getX() + "\t" + tile.getY());
                    for (Layer layer : tile.getLayers()) {
                        int n = 0;
                        for (int i = 0; i < 16384; i++) {
                            n += (layer.getDataSize() == Layer.DataSize.BIT || layer.getDataSize() == Layer.DataSize.BIT_PER_CHUNK)
                                    ? (tile.getBitLayerValue(layer, i & 127, i >> 7) ? 1 : 0)
                                    : (tile.getLayerValue(layer, i & 127, i >> 7) != layer.getDefaultValue() ? 1 : 0);
                        }
                        line.append('\t').append(layer.getClass().getSimpleName()).append(':').append(layer.getName()).append('=').append(n);
                    }
                    stats.println(line);
                }
                if (rect == null || tile.getX() < rect[0] || tile.getY() < rect[1] || tile.getX() > rect[2] || tile.getY() > rect[3]) {
                    empty(tile);
                    // The stream keeps every object it read for later
                    // references: let go of the arrays of this tile.
                    Object[] held = (Object[]) entries.get(handles);
                    int n = size.getInt(handles);
                    for (int i = last; i < n && i < held.length; i++) {
                        if (held[i] instanceof short[] || held[i] instanceof int[] || held[i] instanceof byte[] || held[i] instanceof long[] || held[i] instanceof BitSet) {
                            held[i] = null;
                        }
                    }
                } else {
                    kept++;
                }
                last = size.getInt(handles);
            } catch (ReflectiveOperationException e) {
                throw new IOException(e);
            }
            return object;
        }

        private void empty(Tile tile) throws ReflectiveOperationException {
            for (String name : new String[] {"heightMap", "tallHeightMap", "terrain", "waterLevel", "tallWaterLevel"}) {
                Field f = Tile.class.getDeclaredField(name);
                f.setAccessible(true);
                Object array = f.get(tile);
                if (array != null) {
                    f.set(tile, shared.computeIfAbsent(name, k -> array));
                }
            }
            for (String name : new String[] {"layerData", "bitLayerData"}) {
                Field f = Tile.class.getDeclaredField(name);
                f.setAccessible(true);
                f.set(tile, new HashMap<>());
            }
        }
    }
}
