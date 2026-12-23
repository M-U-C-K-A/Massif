package massif.check;

import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.zip.*;

/**
 * Runs a Minecraft server and looks at every block of the world it opened,
 * for tools/ingame_check.py: whether each is the one Massif wrote (read
 * straight from a copy of the export's region files), whether the game lets
 * it stand where it is (canSurvive), and what the game would make of it if a
 * block beside it changed (updateFromNeighbourShapes). It calls the game by
 * reflection, its classes given by name, so that one source does for a
 * version with its names and for one without.
 *
 * StateCheck names region control -- (the server's own arguments)
 * names: ServerLevel,BlockPos,Block,BlockState,LevelChunk,Level,
 *        BlockStateBase,LevelReader,LevelAccessor,BlockEntity,
 *        EntityBlock,LevelChunk$EntityCreationType
 * Orders come as files in `control`: `<n>.look` (its text: `compare`, to
 * change nothing, or `ask`, which also has what cannot stand scheduled to
 * fall, as a block changed beside it would) or `<n>.tick` (its text: how many
 * random ticks a section takes); each is answered by `<n>.txt`.
 */
public class StateCheck {
    static Class<?> cLevel, cPos, cBlock, cState, cChunk, cWorld, cBase, cReader, cAccessor, cEntity, cHasEntity, cCreate;
    static Constructor<?> newPos;
    static Method getState, canSurvive, reshape, tickChunk, getChunk, entityThere, blockOf;
    static Object level;
    static Executor server;

    static Method find(Class<?> in, Class<?> gives, Class<?>... takes) {
        List<Method> found = new ArrayList<>();
        for (Method m : in.getMethods()) if (m.getReturnType() == gives && Arrays.equals(m.getParameterTypes(), takes) && !m.isBridge()) found.add(m);
        if (found.size() > 1) found.removeIf(m -> !Set.of("overworld", "canSurvive", "getBlockState", "getChunk", "getBlockEntity", "tickChunk", "updateFromNeighbourShapes").contains(m.getName()));
        if (found.size() != 1) throw new IllegalStateException(in + " gives " + gives + ": " + found);
        found.get(0).setAccessible(true);
        return found.get(0);
    }

    public static void main(String[] args) {
        try {
            start(args);
        } catch (Throwable e) {
            e.printStackTrace();
            Runtime.getRuntime().halt(1);
        }
    }

    static void start(String[] args) throws Exception {
        String[] n = args[0].split(",");
        Class<?>[] c = new Class<?>[n.length];
        Path region = Path.of(args[1]), control = Path.of(args[2]);
        Class.forName("net.minecraft.server.Main").getMethod("main", String[].class).invoke(null, (Object) Arrays.copyOfRange(args, 4, args.length));
        for (int i = 0; i < n.length; i++) c[i] = Class.forName(n[i], false, StateCheck.class.getClassLoader());
        cLevel = c[0]; cPos = c[1]; cBlock = c[2]; cState = c[3]; cChunk = c[4]; cWorld = c[5]; cBase = c[6]; cReader = c[7]; cAccessor = c[8]; cEntity = c[9]; cHasEntity = c[10]; cCreate = c[11];
        newPos = cPos.getConstructor(int.class, int.class, int.class);
        getState = find(cWorld, cState, cPos);
        getChunk = find(cWorld, cChunk, int.class, int.class);
        entityThere = find(cChunk, cEntity, cPos, cCreate);
        blockOf = find(cBase, cBlock);
        canSurvive = find(cBase, boolean.class, cReader, cPos);
        reshape = find(cBlock, cState, cState, cAccessor, cPos);
        tickChunk = find(cLevel, void.class, cChunk, int.class);
        Class<?> cServer = Class.forName("net.minecraft.server.MinecraftServer");
        while (server == null) {
            for (Thread t : Thread.getAllStackTraces().keySet()) if (t.getName().equals("Server thread")) server = serverOf(t, cServer);
            Thread.sleep(200);
        }
        Method overworld = find(cServer, cLevel);
        // (On a thread of its own that does not keep a stopped server alive.)
        Thread orders = new Thread(() -> {
            try {
                obey(overworld, region, control);
            } catch (Exception e) {
                e.printStackTrace();
            }
        }, "StateCheck");
        orders.setDaemon(true);
        orders.start();
    }

    static void obey(Method overworld, Path region, Path control) throws Exception {
        for (int k = 0; ; ) {
            Path look = control.resolve(k + ".look"), tick = control.resolve(k + ".tick");
            boolean l = Files.exists(look), t = Files.exists(tick);
            if (!l && !t) { Thread.sleep(200); continue; }
            level = overworld.invoke(server);
            String said;
            try {
                said = l ? look(region, Files.readString(look).trim().equals("ask")) : tick(region, Integer.parseInt(Files.readString(tick).trim()));
            } catch (Throwable e) {
                StringWriter w = new StringWriter();
                e.printStackTrace(new PrintWriter(w));
                said = "FAILED\t" + w.toString().replace('\n', ' ') + "\n";
            }
            Path part = control.resolve(k + ".part");
            Files.writeString(part, said);
            Files.move(part, control.resolve(k + ".txt"), StandardCopyOption.ATOMIC_MOVE);
            k++;
        }
    }

    /** The server a thread runs: what the lambda it was started with holds. */
    static Executor serverOf(Thread t, Class<?> cServer) throws Exception {
        // (Java 21 on keeps it in the thread's `holder`, Java 17 in `target`.)
        Object h = t;
        Field task;
        try {
            Field holder = Thread.class.getDeclaredField("holder");
            holder.setAccessible(true);
            h = holder.get(t);
            task = h.getClass().getDeclaredField("task");
        } catch (NoSuchFieldException e) {
            task = Thread.class.getDeclaredField("target");
        }
        task.setAccessible(true);
        Object run = task.get(h);
        if (run == null) return null;
        for (Field f : run.getClass().getDeclaredFields()) {
            f.setAccessible(true);
            Object v = f.get(run);
            if (v instanceof java.util.concurrent.atomic.AtomicReference<?> r) v = r.get();
            if (cServer.isInstance(v)) return (Executor) v;
        }
        return null;
    }

    static void onServer(Callable<Void> work) throws Exception {
        FutureTask<Void> f = new FutureTask<>(work);
        server.execute(f);
        f.get();
    }

    /** Kinds of what was found, each with its count and its first places. */
    static class Tally {
        final Map<String, long[]> n = new TreeMap<>();
        final Map<String, StringBuilder> at = new HashMap<>();
        void add(String what, int x, int y, int z) {
            long[] c = n.computeIfAbsent(what, k -> new long[1]);
            if (c[0]++ < 6) at.computeIfAbsent(what, k -> new StringBuilder()).append(' ').append(x).append(',').append(y).append(',').append(z);
        }
        void write(String kind, StringBuilder out) {
            n.forEach((k, c) -> out.append(kind).append('\t').append(c[0]).append('\t').append(k).append('\t').append(at.get(k)).append('\n'));
        }
    }

    interface PerChunk { void at(int cx, int cz, Map<String, Object> nbt) throws Exception; }

    static void chunks(Path region, PerChunk each) throws Exception {
        List<Path> files = new ArrayList<>();
        try (DirectoryStream<Path> d = Files.newDirectoryStream(region, "r.*.mca")) { d.forEach(files::add); }
        Collections.sort(files);
        for (Path f : files) {
            String[] p = f.getFileName().toString().split("\\.");
            int rx = Integer.parseInt(p[1]), rz = Integer.parseInt(p[2]);
            byte[] all = Files.readAllBytes(f);
            DataInputStream head = new DataInputStream(new ByteArrayInputStream(all));
            for (int i = 0; i < 1024; i++) {
                int off = (head.readInt() >>> 8) * 4096;
                if (off == 0) continue;
                DataInputStream in = new DataInputStream(new ByteArrayInputStream(all, off, all.length - off));
                int len = in.readInt();
                if (in.readByte() != 2) throw new IOException("a chunk not in zlib");
                DataInputStream z = new DataInputStream(new BufferedInputStream(new InflaterInputStream(new ByteArrayInputStream(all, off + 5, len - 1))));
                z.readByte();
                z.readUTF();
                @SuppressWarnings("unchecked") Map<String, Object> nbt = (Map<String, Object>) read(z, 10);
                int cx = rx * 32 + (i & 31), cz = rz * 32 + (i >> 5);
                onServer(() -> { each.at(cx, cz, nbt); return null; });
            }
        }
    }

    static Object read(DataInputStream in, int tag) throws IOException {
        switch (tag) {
            case 1: return in.readByte();
            case 2: return in.readShort();
            case 3: return in.readInt();
            case 4: return in.readLong();
            case 5: return in.readFloat();
            case 6: return in.readDouble();
            case 7: { byte[] b = new byte[in.readInt()]; in.readFully(b); return b; }
            case 8: return in.readUTF();
            case 9: { int t = in.readByte(), n = in.readInt(); List<Object> l = new ArrayList<>(); for (int i = 0; i < n; i++) l.add(read(in, t)); return l; }
            case 10: { Map<String, Object> m = new HashMap<>(); for (int t; (t = in.readByte()) != 0; ) { String k = in.readUTF(); m.put(k, read(in, t)); } return m; }
            case 11: { int[] a = new int[in.readInt()]; for (int i = 0; i < a.length; i++) a[i] = in.readInt(); return a; }
            case 12: { long[] a = new long[in.readInt()]; for (int i = 0; i < a.length; i++) a[i] = in.readLong(); return a; }
            default: throw new IOException("tag " + tag);
        }
    }

    /** A block state as `name` and its properties, from either spelling. */
    static class Wrote {
        String name;
        Map<String, String> props = new TreeMap<>();
        final IdentityHashMap<Object, Boolean> same = new IdentityHashMap<>();
        @SuppressWarnings("unchecked") Wrote(Object e) {
            if (e instanceof Map<?, ?> m && m.containsKey("")) e = m.get("");
            if (e instanceof String s) { name = s; return; }
            Map<String, Object> m = (Map<String, Object>) e;
            name = (String) m.getOrDefault("Name", m.get("id"));
            Object p = m.getOrDefault("Properties", m.get("properties"));
            if (p != null) ((Map<String, Object>) p).forEach((k, v) -> props.put(k, String.valueOf(v)));
        }
        /** Whether the game's `state` is this one: its name, and each property written. */
        boolean is(Object state) {
            return same.computeIfAbsent(state, s -> {
                String t = text(s);
                int b = t.indexOf('[');
                if (!(b < 0 ? t : t.substring(0, b)).equals(name)) return false;
                Map<String, String> has = new HashMap<>();
                if (b >= 0) for (String kv : t.substring(b + 1, t.length() - 1).split(",")) { int q = kv.indexOf('='); has.put(kv.substring(0, q), kv.substring(q + 1)); }
                return props.entrySet().stream().allMatch(kv -> kv.getValue().equals(has.get(kv.getKey())));
            });
        }
        public String toString() { return props.isEmpty() ? name : name + props.toString().replace('{', '[').replace('}', ']').replace(", ", ","); }
    }

    static final Map<Object, String> TEXTS = new IdentityHashMap<>();
    /** `Block{minecraft:oak_stairs}[facing=east]` without its braces. */
    static String text(Object state) { return TEXTS.computeIfAbsent(state, s -> s.toString().replaceFirst("^Block\\{([^}]*)\\}", "$1")); }

    static final Set<String> PLAIN = Set.of("minecraft:air", "minecraft:cave_air", "minecraft:void_air", "minecraft:stone", "minecraft:deepslate", "minecraft:dirt", "minecraft:tuff", "minecraft:granite", "minecraft:diorite", "minecraft:andesite", "minecraft:bedrock", "minecraft:sandstone", "minecraft:red_sandstone", "minecraft:terracotta");

    @SuppressWarnings("unchecked") static String look(Path region, boolean ask) throws Exception {
        Tally changed = new Tally(), falls = new Tally(), reshaped = new Tally(), lost = new Tally(), bare = new Tally(), seen = new Tally();
        long[] n = new long[4];
        chunks(region, (cx, cz, nbt) -> {
            n[0]++;
            Object chunk = getChunk.invoke(level, cx, cz);
            if (chunk == null) throw new IllegalStateException("no chunk " + cx + "," + cz);
            for (Object o : (List<Object>) nbt.getOrDefault("sections", List.of())) {
                Map<String, Object> sec = (Map<String, Object>) o;
                Map<String, Object> bs = (Map<String, Object>) sec.get("block_states");
                if (bs == null) continue;
                int sy = ((Number) sec.get("Y")).intValue() * 16;
                List<Object> pal = (List<Object>) bs.get("palette");
                Wrote[] palette = pal.stream().map(Wrote::new).toArray(Wrote[]::new);
                long[] data = (long[]) bs.get("data");
                int bits = Math.max(4, 32 - Integer.numberOfLeadingZeros(palette.length - 1)), per = 64 / bits;
                for (int i = 0; i < 4096; i++) {
                    Wrote w = palette[data == null || data.length == 0 ? 0 : (int) (data[i / per] >>> (i % per * bits)) & ((1 << bits) - 1)];
                    int x = cx * 16 + (i & 15), y = sy + (i >> 8), z = cz * 16 + (i >> 4 & 15);
                    Object pos = newPos.newInstance(x, y, z);
                    Object state = getState.invoke(level, pos);
                    n[1]++;
                    if (!w.is(state)) changed.add(w + " -> " + text(state), x, y, z);
                    if (PLAIN.contains(text(state))) continue;
                    n[2]++;
                    seen.add(w.name, x, y, z);
                    // (Asked of the chunk as it is: the world would make it.)
                    if (cHasEntity.isInstance(blockOf.invoke(state)) && entityThere.invoke(chunk, pos, cCreate.getEnumConstants()[2]) == null) bare.add(text(state).split("\\[")[0], x, y, z);
                    if (!ask) continue;
                    if (!(boolean) canSurvive.invoke(state, level, pos)) {
                        Object under = getState.invoke(level, newPos.newInstance(x, y - 1, z)), over = getState.invoke(level, newPos.newInstance(x, y + 1, z));
                        falls.add(text(state) + " over " + text(under).split("\\[")[0] + " under " + text(over).split("\\[")[0], x, y, z);
                    }
                    Object to = reshape.invoke(null, state, level, pos);
                    if (to != state) reshaped.add(text(state) + " -> " + text(to), x, y, z);
                }
            }
            for (Object o : (List<Object>) nbt.getOrDefault("block_entities", List.of())) {
                Map<String, Object> be = (Map<String, Object>) o;
                int x = (Integer) be.get("x"), y = (Integer) be.get("y"), z = (Integer) be.get("z");
                n[3]++;
                if (entityThere.invoke(chunk, newPos.newInstance(x, y, z), cCreate.getEnumConstants()[2]) == null) lost.add(be.get("id") + " in " + text(getState.invoke(level, newPos.newInstance(x, y, z))), x, y, z);
            }
        });
        StringBuilder out = new StringBuilder("COUNT\t" + n[0] + " chunks, " + n[1] + " blocks compared, " + n[2] + (ask ? " asked whether they stand, " : " others than stone and air, ") + n[3] + " block entities\n");
        changed.write("CHANGED", out);
        falls.write("FALLS", out);
        reshaped.write("RESHAPED", out);
        lost.write("LOST", out);
        bare.write("BARE", out);
        seen.write("SEEN", out);
        return out.toString();
    }

    static String tick(Path region, int speed) throws Exception {
        long[] n = new long[1];
        chunks(region, (cx, cz, nbt) -> { n[0]++; tickChunk.invoke(level, getChunk.invoke(level, cx, cz), speed); });
        return "TICKED\t" + n[0] + " chunks\n";
    }
}
