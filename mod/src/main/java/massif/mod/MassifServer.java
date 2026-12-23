/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.LongStream;
import java.util.stream.Stream;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.PalettedContainerRO;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.chunk.storage.SerializableChunkData;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.storage.LevelResource;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The link's side in the world, on the integrated server of a world played alone: the land around the player sent to
 * their game for Massif to open, the changes made in Massif written into the world, outlined and logged, and undone or
 * redone. What it keeps is in {@link Journal}. Only the player whose world it is may ask anything of it
 * ({@link #owner}), and it does not run on a dedicated server.
 *
 * <p>What the game asks ({@code op}): {@code area} (the land around the player, or all the world's), {@code more} (its next
 * chunks), {@code write} (a change, in parts), {@code undo} and {@code redo} (the player's last), {@code sync} and
 * {@code pace} (what changes in the world sent back), {@code color} and {@code teleport}. What it answers: {@code chunks},
 * {@code synced}, {@code state} (what the player can undo, and what just happened) and {@code flash} (what changed, outlined).
 */
public final class MassifServer {
	static final Logger LOG = LoggerFactory.getLogger("massif");
	/** Chunks sent each side of the player's: 33 × 33 chunks, 528 blocks a side. */
	static final int RADIUS = 16;
	/** Chunks sent at most for the whole world, the nearest to the player first: 128 × 128 chunks, 2,048 blocks a side. */
	static final int MOST = 16_384;
	private static final Pattern REGION = Pattern.compile("r\\.(-?\\d+)\\.(-?\\d+)\\.mca");
	/** Blocks written per task of the server's: about 40 ms of it, the world ticking between them. */
	private static final int SLICE = 120_000;
	/** Chunks sent per message: the game asks for the next ones as each comes in. */
	private static final int BATCH = 32;
	static Journal journal;
	/** Each player's link. Kept while the game runs, so that a singleplayer world rejoined for a new height keeps it. */
	private static final Map<UUID, Session> sessions = new HashMap<>();

	/**
	 * The land sent to a player's Massif: its chunks in the order sent, and the box around them; how much of it is
	 * sent, a change coming in parts, and the player's writes still to do, one after the other.
	 */
	private static final class Session {
		final Path world;
		final long seq;
		final ResourceKey<Level> dimension;
		/** The chunks the player's Massif has; those sent for this request, the nearest first ({@link #send}). */
		final long[] order;
		long[] send;
		/** When it was asked: what was saved since is sent again by a Whole world asked once more. */
		final long since = System.currentTimeMillis();
		final Set<Long> chunks = new HashSet<>();
		final int[] area = {Integer.MAX_VALUE, Integer.MAX_VALUE, Integer.MIN_VALUE, Integer.MIN_VALUE};
		int sent;
		/** What changes in the world goes to the player's Massif (the G screen's Sync switch). */
		boolean sync;
		/** The changed chunks not sent back yet (see {@link #heartbeat}). */
		final Set<Long> pending = new LinkedHashSet<>();
		/** Massif's pace: ticks between two sends (0: every tick), and chunks sent back at most in {@link #WINDOW} ticks. */
		int every, limit = 200;
		/** The tick of the last send and of the window's start, and the chunks sent in it. */
		long last, window;
		int used;
		/** The last of the player's Massif's sends written whole: what a chunk sent back to it then holds. */
		long written;
		/** What the blocks of data (chests, signs…) the player's Massif wrote over held, by place: given back with the block, should it come back (an undo in Massif). */
		final Map<Long, WorldBridge.Held> held = new HashMap<>();
		/** Where the world did not hold what the player's Massif had there, what it held (see {@link WorldBridge#write}). */
		final Map<Long, WorldBridge.Back> backs = new HashMap<>();
		final List<WorldBridge.Written> parts = new ArrayList<>();
		CompletableFuture<?> queue = CompletableFuture.completedFuture(null);

		Session(Path world, long seq, ResourceKey<Level> dimension, long[] order) {
			this.world = world;
			this.seq = seq;
			this.dimension = dimension;
			this.order = order;
			this.send = order;
			for (long c : order) {
				chunks.add(c);
				area[0] = Math.min(area[0], ChunkPos.getX(c));
				area[1] = Math.min(area[1], ChunkPos.getZ(c));
				area[2] = Math.max(area[2], ChunkPos.getX(c));
				area[3] = Math.max(area[3], ChunkPos.getZ(c));
			}
		}

		boolean inside(int cx, int cz) {
			return chunks.contains(ChunkPos.pack(cx, cz));
		}

		/** The chunks the player's game has of this land: all but those of this request not sent yet (cancelled, or still coming). */
		Set<Long> had() {
			Set<Long> had = new HashSet<>(chunks);
			for (int i = sent; i < send.length; i++) had.remove(send[i]);
			return had;
		}
	}

	static void started(MinecraftServer server) {
		journal = Journal.load(server.getWorldPath(LevelResource.ROOT).resolve("massif"));
	}

	static void stopped() {
		journal = null;
		Journal.flush();
	}

	static void left(ServerPlayer p) {
		after(p, () -> commit(p));
	}

	/** Whether the player may work with Massif here: the one whose world it is, on their own computer. No one else, a guest of a world opened to LAN neither. */
	static boolean owner(ServerPlayer p) {
		MinecraftServer server = p.level().getServer();
		return !server.isDedicatedServer() && server.isSingleplayerOwner(p.nameAndId());
	}

	static void receive(ServerPlayer p, CompoundTag m) {
		if (journal == null) return;
		String op = m.getStringOr("op", "");
		if (!owner(p)) {
			LOG.warn("Massif: {} asked {}, refused: the world is not theirs", p.getPlainTextName(), op);
			return;
		}
		switch (op) {
			case "area" -> after(p, () -> area(p, m.getBooleanOr("whole", false), m.getBooleanOr("sync", false), m.getLongOr("keep", -1)));
			case "sync" -> {
				Session s = session(p);
				if (s != null) s.sync = m.getBooleanOr("on", false);
				syncing();
			}
			case "more" -> more(p, m.getLongOr("seq", 0));
			case "write" -> write(p, m);
			case "undo", "redo" -> after(p, () -> undo(p, op.equals("redo")));
			case "pace" -> {
				Session s = session(p);
				if (s == null) return;
				s.every = Math.clamp(m.getIntOr("every", 0), 0, 60_000) / 50;
				s.limit = Math.max(1, m.getIntOr("limit", 200));
			}
			case "color" -> {
				journal.color = m.getIntOr("color", Journal.COLOR) & 0xFFFFFF;
				journal.save();
				state(p, null);
			}
			case "teleport" -> teleport(p, m.getIntOr("x", 0), m.getIntOr("z", 0));
			default -> LOG.warn("Massif: {} sent {}, unknown", p.getPlainTextName(), op);
		}
	}

	/** What the player's game shows: their colour, what they can undo and redo, and what just happened. */
	static void state(ServerPlayer p, Component said) {
		if (journal == null || !owner(p)) return;
		int[] undos = journal.undos(p.getUUID());
		CompoundTag m = Net.op("state");
		m.putInt("color", journal.color);
		m.putInt("undos", undos[0]);
		m.putInt("redos", undos[1]);
		if (said != null) m.put("said", ComponentSerialization.CODEC.encodeStart(NbtOps.INSTANCE, said).getOrThrow());
		Net.send(p, m);
	}

	/**
	 * The land around the player, or all the world's ({@code whole}: the chunks saved in the dimension and those
	 * around the player, the nearest first, at most {@link #MOST}), for their Massif: sent in batches, the first at once.
	 * Asked again while the player's game still has the land it was sent ({@code keep}, that request's seq), only the
	 * chunks it lacks and those saved or changed since are sent, into that land: always for Whole world, and for the
	 * land around the player while at least half of it is had already and the land kept stays small (4 areas at most).
	 */
	private static void area(ServerPlayer p, boolean whole, boolean sync, long keep) {
		commit(p);
		int radius = RADIUS;
		ChunkPos at = p.chunkPosition();
		Set<Long> all = new HashSet<>();
		for (int dz = -radius; dz <= radius; dz++) {
			for (int dx = -radius; dx <= radius; dx++) all.add(ChunkPos.pack(at.x() + dx, at.z() + dz));
		}
		Path root = p.level().getServer().getWorldPath(LevelResource.ROOT);
		Path region = DimensionType.getStorageFolder(p.level().dimension(), root).resolve("region");
		Map<Long, Integer> stamps = new HashMap<>();
		if (whole) saved(region, stamps, null);
		all.addAll(stamps.keySet());
		long[] order = all.stream().sorted(Comparator.comparingLong(c -> {
			long dx = ChunkPos.getX(c) - at.x(), dz = ChunkPos.getZ(c) - at.z();
			return dx * dx + dz * dz;
		})).limit(MOST).mapToLong(Long::longValue).toArray();
		Session before = session(p);
		Set<Long> had = before == null ? Set.of() : before.had();
		boolean kept = before != null && before.seq == keep && before.dimension.equals(p.level().dimension())
			&& (whole || Arrays.stream(order).filter(had::contains).count() * 2 >= order.length && before.chunks.size() <= 4L * order.length);
		Session s;
		if (kept) {
			ServerLevel level = p.level();
			// Only the region files under the area: Whole world read them all already.
			if (!whole) saved(region, stamps, new int[] {at.x() - radius, at.z() - radius, at.x() + radius, at.z() + radius});
			// The game saves a chunk's header time in seconds: a second's margin.
			long since = before.since / 1000 - 1;
			long[] send = Arrays.stream(order).filter(c -> {
				if (!had.contains(c) || stamps.getOrDefault(c, 0) >= since) return true;
				LevelChunk loaded = level.getChunkSource().getChunkNow(ChunkPos.getX(c), ChunkPos.getZ(c));
				return loaded != null && loaded.isUnsaved();
			}).toArray();
			s = new Session(root, keep, before.dimension, LongStream.concat(Arrays.stream(before.order), Arrays.stream(order)).distinct().toArray());
			s.send = send;
		} else {
			s = new Session(root, System.currentTimeMillis(), p.level().dimension(), order);
		}
		s.sync = sync;
		if (before != null) {
			s.every = before.every;
			s.limit = before.limit;
			if (kept) {
				s.held.putAll(before.held);
				s.backs.putAll(before.backs);
			}
		}
		sessions.put(p.getUUID(), s);
		syncing();
		state(p, all.size() > MOST ? Component.translatable("massif.status.most", MOST, all.size()) : null);
		more(p, s.seq);
	}

	/**
	 * Adds the chunks a dimension's region files hold, as their headers list them, with when each was saved (seconds):
	 * of all of them, or of those reaching the chunks {@code within}, {@code [x0, z0, x1, z1]} inclusive.
	 */
	static void saved(Path region, Map<Long, Integer> out, int[] within) {
		if (!Files.isDirectory(region)) return;
		try (Stream<Path> files = Files.list(region)) {
			for (Path f : files.toList()) {
				Matcher n = REGION.matcher(f.getFileName().toString());
				if (!n.matches()) continue;
				int rx = Integer.parseInt(n.group(1)), rz = Integer.parseInt(n.group(2));
				if (within != null && (rx * 32 + 31 < within[0] || rx * 32 > within[2] || rz * 32 + 31 < within[1] || rz * 32 > within[3])) continue;
				byte[] header;
				try (InputStream in = Files.newInputStream(f)) {
					header = in.readNBytes(8192);
				}
				if (header.length < 8192) continue;
				ByteBuffer b = ByteBuffer.wrap(header);
				for (int i = 0; i < 1024; i++) {
					if (b.getInt(i * 4) != 0) out.put(ChunkPos.pack(rx * 32 + (i & 31), rz * 32 + (i >> 5)), b.getInt(4096 + i * 4));
				}
			}
		} catch (IOException e) {
			LOG.warn("Massif: the region files in {} could not all be read", region, e);
		}
	}

	/** Runs once the player's writes asked for so far are done, or at once without a link. */
	private static void after(ServerPlayer p, Runnable r) {
		Session s = session(p);
		if (s == null) {
			r.run();
			return;
		}
		s.queue = s.queue.thenRunAsync(r, p.level().getServer()).exceptionally(e -> {
			LOG.error("Massif", e);
			return null;
		});
	}

	/**
	 * Loads in the background the chunks of these blocks, and the chunks {@code more}, that are not loaded: written
	 * beyond the players' sight, they are not read one by one on the server's thread.
	 */
	static CompletableFuture<?> load(ServerLevel level, long[] pos, Set<Long> more) {
		Set<Long> chunks = new HashSet<>(more);
		for (long q : pos) chunks.add(ChunkPos.pack(BlockPos.getX(q) >> 4, BlockPos.getZ(q) >> 4));
		List<CompletableFuture<?>> loading = new ArrayList<>();
		for (long c : chunks) {
			int x = ChunkPos.getX(c), z = ChunkPos.getZ(c);
			if (level.getChunkSource().getChunkNow(x, z) == null) loading.add(level.getChunkSource().getChunkFuture(x, z, ChunkStatus.FULL, true));
		}
		return CompletableFuture.allOf(loading.toArray(CompletableFuture[]::new));
	}

	/** The player's link in this world: one left from another world opened in the same game is not theirs here. */
	private static Session session(ServerPlayer p) {
		Session s = sessions.get(p.getUUID());
		return s != null && s.world.equals(p.level().getServer().getWorldPath(LevelResource.ROOT)) ? s : null;
	}

	/** The next chunks of the land asked for, as the world has them: loaded ones as they are now, the others as saved. */
	private static void more(ServerPlayer p, long seq) {
		Session s = session(p);
		ServerLevel level = s == null || s.seq != seq ? null : p.level().getServer().getLevel(s.dimension);
		if (level == null) return;
		int total = s.send.length;
		List<CompletableFuture<Optional<CompoundTag>>> chunks = new ArrayList<>();
		List<ChunkPos> where = new ArrayList<>();
		for (; s.sent < total && chunks.size() < BATCH; s.sent++) {
			ChunkPos pos = ChunkPos.unpack(s.send[s.sent]);
			LevelChunk chunk = level.getChunkSource().getChunkNow(pos.x(), pos.z());
			// One read from disk may be the copy waiting to be written: changed only once copied.
			chunks.add(chunk != null ? CompletableFuture.completedFuture(Optional.of(saved(level, chunk))) : level.getChunkSource().chunkMap.read(pos).thenApply(t -> t.map(CompoundTag::copy)));
			where.add(pos);
		}
		int sent = s.sent;
		CompletableFuture.allOf(chunks.toArray(CompletableFuture[]::new)).handleAsync((v, error) -> {
			if (error != null) LOG.warn("Massif: chunks for {} could not be read", p.getPlainTextName(), error);
			ListTag list = new ListTag();
			long[] at = new long[chunks.size()];
			for (int k = 0; k < chunks.size(); k++) {
				CompletableFuture<Optional<CompoundTag>> c = chunks.get(k);
				if (c.isCompletedExceptionally() || c.join().isEmpty()) continue;
				at[list.size()] = where.get(k).pack();
				list.add(withoutLight(c.join().get()));
			}
			CompoundTag m = Net.op("chunks");
			m.putLongArray("at", Arrays.copyOf(at, list.size()));
			m.putLong("seq", s.seq);
			m.putString("dimension", s.dimension.identifier().toString());
			m.putIntArray("area", s.area);
			m.putInt("sent", sent);
			m.putInt("total", total);
			m.put("chunks", list);
			Net.send(p, m);
			return null;
		}, level.getServer());
	}

	/** A loaded chunk as the world would save it, without its light. */
	private static CompoundTag saved(ServerLevel level, LevelChunk chunk) {
		return SerializableChunkData.copyOf(level, chunk).write();
	}

	/** The ticks the limit of chunks sent back counts over: 5 s. */
	private static final int WINDOW = 100;
	/** Who a chunk was changed by: the game (a player building, an explosion, water flowing) or no one in particular. */
	private static final UUID GAME = new UUID(0, 0);
	/** The player whose Massif is being written into the world, on the server's thread; null otherwise. */
	static UUID writer;
	/** The chunks changed since the last tick, by dimension, and by whom (several: {@link #GAME}). */
	private static final Map<ResourceKey<Level>, Map<Long, UUID>> changes = new HashMap<>();
	private static int ticks;
	/** Some player's Massif is kept in sync: only then are the changes of the world noted, block by block. */
	private static boolean syncing;
	/**
	 * The world changing by itself (random and scheduled ticks: water flowing, kelp growing, leaves falling, see
	 * {@code ServerLevelMixin}): not built by anyone, it is not sent to the Massifs kept in sync, which would take
	 * their chunks in again for nothing, often around what they just sent.
	 */
	public static int natural;

	private static void syncing() {
		syncing = sessions.values().stream().anyMatch(s -> s.sync);
	}

	/** A block of a server's world changed (see {@code LevelChunkMixin}), or Massif wrote into the chunk. */
	public static void touched(ServerLevel level, long chunk) {
		if (!syncing || journal == null || natural > 0 && writer == null || !level.getServer().isSameThread()) return;
		changes.computeIfAbsent(level.dimension(), d -> new HashMap<>()).merge(chunk, writer != null ? writer : GAME, (a, b) -> a.equals(b) ? a : GAME);
	}

	/**
	 * Each tick: the chunks changed, of the land each player's Massif has, sent to it at once when it is kept in sync, as
	 * the world holds them now; but those only their own Massif changed, which it has already. At most its limit of
	 * chunks every 5 s, and no sooner than its interval: the others wait, none is left out.
	 */
	static void heartbeat(MinecraftServer server) {
		// No tick runs now: a tick cut short by an error does not leave the world's changes ignored.
		natural = 0;
		ticks++;
		Map<ResourceKey<Level>, Map<Long, UUID>> changed = new HashMap<>(changes);
		changes.clear();
		for (ServerPlayer p : server.getPlayerList().getPlayers()) {
			Session s = session(p);
			if (s == null) continue;
			if (!s.sync) {
				s.pending.clear();
				continue;
			}
			changed.getOrDefault(s.dimension, Map.of()).forEach((c, by) -> {
				if (!by.equals(p.getUUID()) && s.chunks.contains(c)) s.pending.add(c);
			});
			if (ticks - s.window >= WINDOW) {
				s.window = ticks;
				s.used = 0;
			}
			ServerLevel level = server.getLevel(s.dimension);
			if (level == null || s.pending.isEmpty() || s.used >= s.limit || ticks - s.last < s.every) continue;
			List<Long> chunks = s.pending.stream().limit(s.limit - s.used).toList();
			chunks.forEach(s.pending::remove);
			s.used += chunks.size();
			s.last = ticks;
			for (int from = 0; from < chunks.size(); from += BATCH) {
				ListTag list = new ListTag();
				List<Long> at = new ArrayList<>();
				for (long c : chunks.subList(from, Math.min(chunks.size(), from + BATCH))) {
					LevelChunk chunk = level.getChunkSource().getChunkNow(ChunkPos.getX(c), ChunkPos.getZ(c));
					if (chunk == null) continue;
					list.add(withoutLight(saved(level, chunk)));
					at.add(c);
				}
				CompoundTag m = Net.op("synced");
				m.putLong("seq", s.seq);
				m.putLong("n", s.written);
				m.putLongArray("at", at.stream().mapToLong(Long::longValue).toArray());
				m.put("chunks", list);
				Net.send(p, m);
			}
		}
	}

	/** Light is the game's to work out: the land weighs half as much without it. */
	private static CompoundTag withoutLight(CompoundTag chunk) {
		for (Tag s : chunk.getListOrEmpty(SerializableChunkData.SECTIONS_TAG)) {
			if (!(s instanceof CompoundTag c)) continue;
			c.remove(SerializableChunkData.BLOCK_LIGHT_TAG);
			c.remove(SerializableChunkData.SKY_LIGHT_TAG);
		}
		return chunk;
	}

	/**
	 * A change made in the player's Massif, or a part of it: written only where their Massif may change the world (the
	 * land it was sent, within the world's height), outlined for everyone there, and logged once its last part is in.
	 */
	private static void write(ServerPlayer p, CompoundTag m) {
		Session s = session(p);
		MinecraftServer server = p.level().getServer();
		if (s == null || s.seq != m.getLongOr("seq", 0)) {
			// The server restarted since the land was sent: nothing to check the change against.
			state(p, Component.translatable("massif.status.expired"));
			return;
		}
		ServerLevel level = server.getLevel(s.dimension);
		if (level == null) return;
		long[] pos = m.getLongArray("pos").orElse(new long[0]);
		int[] ids = m.getIntArray("states").orElse(new int[0]), had = m.getIntArray("from").orElse(new int[0]);
		int n = Math.min(pos.length, ids.length), kept = 0;
		long[] at = new long[n];
		BlockState[] to = new BlockState[n], from = new BlockState[n];
		BlockPos.MutableBlockPos b = new BlockPos.MutableBlockPos();
		for (int k = 0; k < n; k++) {
			BlockState state = Block.BLOCK_STATE_REGISTRY.byId(ids[k]);
			b.set(pos[k]);
			if (state == null || !s.inside(b.getX() >> 4, b.getZ() >> 4) || level.isOutsideBuildHeight(b)) continue;
			at[kept] = pos[k];
			from[kept] = k < had.length ? Block.BLOCK_STATE_REGISTRY.byId(had[k]) : null;
			to[kept++] = state;
		}
		if (kept < n) LOG.warn("Massif: {} of {}'s {} blocks were left out: outside the land sent, or unknown", n - kept, p.getPlainTextName(), n);
		PalettedContainerFactory factory = PalettedContainerFactory.create(server.registryAccess());
		Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomes = new HashMap<>();
		for (Tag t : m.getListOrEmpty("biomes")) {
			if (!(t instanceof CompoundTag c) || c.get("biomes") == null) continue;
			long chunk = c.getLongOr("chunk", 0);
			if (!s.inside(ChunkPos.getX(chunk), ChunkPos.getZ(chunk))) continue;
			if (level.isOutsideBuildHeight(SectionPos.sectionToBlockCoord(c.getIntOr("y", Integer.MIN_VALUE >> 4)))) continue;
			SectionBiomes.sent(factory, c.get("biomes")).ifPresent(section -> biomes.computeIfAbsent(chunk, k -> new HashMap<>()).put(c.getIntOr("y", 0), section));
		}
		// What the blocks of data hold (a sign's text, a chest's loot table), of blocks of this change only.
		Map<Long, CompoundTag> data = new HashMap<>();
		Set<Long> holds = new HashSet<>();
		for (int k = 0; k < kept; k++) if (to[k].hasBlockEntity()) holds.add(at[k]);
		for (Tag t : m.getListOrEmpty("data")) {
			if (t instanceof CompoundTag c && c.get("holds") instanceof CompoundTag h && holds.contains(c.getLongOr("at", Long.MIN_VALUE))) data.put(c.getLongOr("at", 0), h);
		}
		long[] where = Arrays.copyOf(at, kept);
		BlockState[] what = Arrays.copyOf(to, kept), told = Arrays.copyOf(from, kept);
		boolean first = m.getBooleanOr("first", true), more = m.getBooleanOr("more", false);
		long send = m.getLongOr("n", 0);
		if (first && !more && where.length == 0 && biomes.isEmpty()) {
			// A send that changed nothing here: the world has it all the same, once the writes before it are in.
			after(p, () -> s.written = Math.max(s.written, send));
			return;
		}
		long[] took = {0};
		// After the player's writes before it, once its chunks are loaded.
		s.queue = s.queue.thenComposeAsync(v -> load(level, where, biomes.keySet()), server).thenComposeAsync(v -> {
			if (first) commit(p);
			return sliced(server, where.length, false, (lo, hi, last) -> {
				long t = System.nanoTime();
				writer = p.getUUID();
				try {
					s.parts.add(WorldBridge.write(level, Arrays.copyOfRange(where, lo, hi), Arrays.copyOfRange(told, lo, hi), Arrays.copyOfRange(what, lo, hi), last ? biomes : Map.of(), data, s.held, s.backs));
				} finally {
					writer = null;
				}
				took[0] += System.nanoTime() - t;
			});
		}, server).thenRunAsync(() -> {
			LOG.info("Massif: {} blocks of {}'s written in {} ms of the server's", where.length, p.getPlainTextName(), took[0] / 1_000_000);
			flash(p, where);
			if (more) return;
			s.written = Math.max(s.written, send);
			Journal.Entry e = commit(p);
			if (e != null) state(p, e.chunks == 0 ? Component.translatable("massif.status.written", e.blocks) : Component.translatable("massif.status.written_biomes", e.blocks, e.chunks));
		}, server).exceptionally(error -> {
			LOG.error("Massif: {}'s change could not be written", p.getPlainTextName(), error);
			return null;
		});
	}

	/** The parts of a player's change written so far, logged as one change; null if nothing changed. */
	private static Journal.Entry commit(ServerPlayer p) {
		Session s = session(p);
		if (journal == null || s == null || s.parts.isEmpty()) return null;
		WorldBridge.Written w = WorldBridge.Written.concat(s.parts);
		s.parts.clear();
		if (w.blocks() == 0 && w.biomesWere().isEmpty()) return null;
		MinecraftServer server = p.level().getServer();
		Journal.Entry e = journal.add(p.getUUID(), p.getPlainTextName(), s.dimension.identifier().toString(), w, PalettedContainerFactory.create(server.registryAccess()));
		LOG.info("Massif: change {} by {}: {} blocks, the biomes of {} chunks", e.id, e.name, e.blocks, e.chunks);
		return e;
	}

	/**
	 * The player's last change of the log put back (undo) or written again (redo). A block comes back only
	 * where the world still holds what the change wrote (for a redo, what it replaced): what others changed since stays.
	 */
	private static void undo(ServerPlayer p, boolean redo) {
		commit(p);
		Journal.Entry e = journal.last(p.getUUID(), redo);
		if (e == null) return;
		MinecraftServer server = p.level().getServer();
		ServerLevel level = server.getLevel(ResourceKey.create(Registries.DIMENSION, Identifier.parse(e.dimension)));
		if (level == null) return;
		// Marked at once, so that a second press does not take it twice.
		e.undone = !redo;
		Journal j = journal;
		j.save();
		j.read(e, level.registryAccess().lookupOrThrow(Registries.BLOCK), PalettedContainerFactory.create(server.registryAccess()))
			// Its chunks loaded first, in the background.
			.thenComposeAsync(w -> load(level, w.pos(), (redo ? w.biomesNow() : w.biomesWere()).keySet()).thenApply(v -> w), server)
			.whenCompleteAsync((w, error) -> {
			if (error != null) {
				e.undone = redo;
				j.save();
				LOG.error("Massif: change {} could not be read back", e.id, error);
				state(p, Component.translatable("massif.status.failed", String.valueOf(error.getMessage())));
				return;
			}
			BlockState[] from = redo ? w.was() : w.now(), to = redo ? w.now() : w.was();
			var biomes = redo ? w.biomesNow() : w.biomesWere();
			AtomicInteger written = new AtomicInteger();
			// The last block first, as it was written.
			sliced(server, w.blocks(), true, (a, b, last) -> {
				writer = p.getUUID();
				try {
					written.addAndGet(WorldBridge.swap(level, Arrays.copyOfRange(w.pos(), a, b), Arrays.copyOfRange(from, a, b), Arrays.copyOfRange(to, a, b), last ? biomes : Map.of(), redo ? w.heldNow() : w.heldWere()));
				} finally {
					writer = null;
				}
			}).thenRun(() -> {
				int n = written.get();
				flash(p, w.pos());
				LOG.info("Massif: {} {} change {} by {}: {} of its {} blocks", p.getPlainTextName(), redo ? "redid" : "undid", e.id, e.name, n, w.blocks());
				state(p, Component.translatable(redo ? "massif.status.redone" : "massif.status.undone", n));
			});
		}, server);
	}

	/** One slice of a large write: blocks {@code from} to {@code to}; the {@code last} one written also gives the biomes. */
	private interface Slice {
		void write(int from, int to, boolean last);
	}

	/**
	 * Writes {@code n} blocks in slices of {@link #SLICE}, each a task of the server's own, in order (from the end when
	 * {@code back}): the server ticks between them, so that a large change does not hold up the world.
	 */
	private static CompletableFuture<Void> sliced(MinecraftServer server, int n, boolean back, Slice slice) {
		CompletableFuture<Void> done = CompletableFuture.completedFuture(null);
		int count = Math.max(1, (n + SLICE - 1) / SLICE);
		for (int i = 0; i < count; i++) {
			int k = back ? count - 1 - i : i, from = k * SLICE, to = Math.min(n, from + SLICE);
			boolean last = i == count - 1;
			done = done.thenRunAsync(() -> slice.write(from, to, last), server);
		}
		return done;
	}

	/** Massif's map sent the player to a column, on its ground. */
	private static void teleport(ServerPlayer p, int x, int z) {
		ServerLevel level = p.level();
		if (!level.getWorldBorder().isWithinBounds(x, z)) return;
		level.getChunk(x >> 4, z >> 4);
		int y = level.getHeight(Heightmap.Types.MOTION_BLOCKING, x, z);
		p.teleportTo(level, x + 0.5, y, z + 0.5, Set.of(), p.getYRot(), p.getXRot(), true);
	}

	/** The player sees what changed outlined, in their colour. */
	private static void flash(ServerPlayer p, long[] pos) {
		if (pos.length == 0 || journal == null) return;
		int color = journal.color;
		// Boxed away from the server's thread: millions of blocks take a while.
		CompletableFuture.supplyAsync(() -> WorldBridge.boxes(pos)).thenAcceptAsync(boxes -> {
			CompoundTag m = Net.op("flash");
			m.putInt("color", color);
			m.putIntArray("boxes", boxes);
			Net.send(p, m);
		}, p.level().getServer());
	}
}
