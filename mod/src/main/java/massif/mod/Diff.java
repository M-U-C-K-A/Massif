/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.TreeSet;
import massif.mod.mixin.RegionFileStorageAccess;
import net.minecraft.core.BlockPos;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.PalettedContainer;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.dimension.DimensionType;

/**
 * What each change of Massif's map changes in the world, block by block and biome by biome. A send names the chunks
 * to compare, each with what Massif sent before for it, the land as first imported to begin with: only what Massif
 * changed comes out, whatever tool changed it, and never what an import and an export round off on their way
 * (the same both times). Runs on a thread of its own; nothing here touches the world.
 */
final class Diff {
	/** The blocks to write, what Massif had there before ({@code from}), what those that hold data (a sign, a chest) are to hold, by place, and the biomes of whole sections as Massif wrote them (chunk → section Y → biomes), for the server to read with its own biomes. */
	record Changes(long[] pos, BlockState[] from, BlockState[] state, Map<Long, CompoundTag> data, Map<Long, Map<Integer, Tag>> biomes) {
		int blocks() {
			return pos.length;
		}

		boolean isEmpty() {
			return pos.length == 0 && biomes.isEmpty();
		}
	}

	private final PalettedContainerFactory factory;
	private final ResourceKey<Level> dimension;
	/** The chunks the game sent Massif: only those come back. */
	private volatile Set<Long> land;
	/** Massif's sections as last seen, block states and biomes: chunk → section Y → section. */
	private final Map<Long, Map<Integer, CompoundTag>> known = new HashMap<>();
	/** The send each chunk was last compared in, to compare again once the world grows taller. */
	private final Map<Long, Path> latest = new HashMap<>();
	private volatile int minSection, maxSection;

	/** Blocks sent to the server per message: a larger change goes in parts, logged as one. */
	static final int PART = 500_000;
	/** The most a block's data weighs, and all of a message's: the rest come in empty. */
	private static final int MOST_HELD = 64 << 10, MOST_DATA = 4 << 20;

	/** A change as the server's {@code write} messages, in parts of {@link #PART} blocks that it logs as one: the sends up to {@code upTo} once written. */
	static List<CompoundTag> writes(Changes c, long seq, long upTo) {
		List<CompoundTag> out = new ArrayList<>();
		int n = c.blocks(), parts = Math.max(1, (n + PART - 1) / PART);
		for (int i = 0; i < parts; i++) {
			int from = i * PART, to = Math.min(n, from + PART);
			int[] states = new int[to - from], had = new int[to - from];
			for (int k = from; k < to; k++) {
				states[k - from] = Block.getId(c.state()[k]);
				had[k - from] = Block.getId(c.from()[k]);
			}
			CompoundTag m = Net.op("write");
			m.putLong("seq", seq);
			m.putLong("n", upTo);
			m.putBoolean("first", i == 0);
			m.putBoolean("more", i < parts - 1);
			m.putLongArray("pos", java.util.Arrays.copyOfRange(c.pos(), from, to));
			m.putIntArray("states", states);
			m.putIntArray("from", had);
			ListTag data = new ListTag();
			int weight = 0;
			for (int k = from; k < to && !c.data().isEmpty(); k++) {
				CompoundTag holds = c.data().get(c.pos()[k]);
				if (holds == null || (weight += holds.sizeInBytes()) > MOST_DATA) continue;
				CompoundTag d = new CompoundTag();
				d.putLong("at", c.pos()[k]);
				d.put("holds", holds);
				data.add(d);
			}
			if (!data.isEmpty()) m.put("data", data);
			if (i == parts - 1) {
				ListTag biomes = new ListTag();
				c.biomes().forEach((chunk, sections) -> sections.forEach((y, section) -> {
					CompoundTag b = new CompoundTag();
					b.putLong("chunk", chunk);
					b.putInt("y", y);
					b.put("biomes", section);
					biomes.add(b);
				}));
				m.put("biomes", biomes);
			}
			out.add(m);
		}
		return out;
	}

	Diff(PalettedContainerFactory factory, ResourceKey<Level> dimension, Set<Long> land, int minSection, int maxSection) {
		this.factory = factory;
		this.dimension = dimension;
		this.land = land;
		limits(minSection, maxSection);
	}

	/** The land grown (Whole world asked again): a send of all of it compares the chunks added too. */
	void land(Set<Long> land) {
		this.land = land;
	}

	/**
	 * The world's build limits, in sections. What Massif sends past them is kept back, and comes out once the
	 * limits reach it (the world rejoined with Massif's height).
	 */
	void limits(int minSection, int maxSection) {
		this.minSection = minSection;
		this.maxSection = maxSection;
	}

	/**
	 * What a send changes, chunk by chunk among those it says to compare: since the send before for a chunk the game
	 * compared already, since the land as imported ({@code base}) for one met for the first time.
	 */
	Changes next(Link.Sent sent) throws IOException {
		LongArrays out = new LongArrays();
		Map<Long, CompoundTag> data = new HashMap<>();
		Map<Long, Map<Integer, Tag>> biomes = new HashMap<>();
		// Taken in by Massif as the world has them: what it sent before no longer says what changed.
		for (int[] c : sent.rebased()) {
			if (c == null || c.length != 2) continue;
			known.remove(ChunkPos.pack(c[0], c[1]));
			latest.remove(ChunkPos.pack(c[0], c[1]));
		}
		try (RegionFileStorage to = storage(sent.sent()); RegionFileStorage from = sent.base() == null ? null : storage(sent.base())) {
			for (long key : chunks(land, sent.chunks())) {
				ChunkPos pos = ChunkPos.unpack(key);
				CompoundTag now = to.read(pos);
				int added = out.n;
				if (now == null) continue;
				Map<Integer, CompoundTag> was = known.get(key);
				if (was == null) {
					CompoundTag first = from == null ? null : from.read(pos);
					// Not in the land as imported: nothing to compare it with, so nothing of it is trusted.
					if (first == null) continue;
					was = sections(first);
				}
				compare(key, was, sections(now), out, biomes);
				data(now, out, added, data);
				latest.put(key, sent.sent());
			}
		}
		return new Changes(out.pos(), out.from(), out.states(), data, biomes);
	}

	/** What the sends hold past the world's limits as they were: compared again, once the world grew taller. */
	Changes again() throws IOException {
		LongArrays out = new LongArrays();
		Map<Long, CompoundTag> data = new HashMap<>();
		Map<Long, Map<Integer, Tag>> biomes = new HashMap<>();
		Map<Path, List<Long>> byFolder = new HashMap<>();
		latest.forEach((key, folder) -> byFolder.computeIfAbsent(folder, f -> new ArrayList<>()).add(key));
		for (Map.Entry<Path, List<Long>> e : byFolder.entrySet()) {
			try (RegionFileStorage to = storage(e.getKey())) {
				for (long key : e.getValue()) {
					CompoundTag now = to.read(ChunkPos.unpack(key));
					if (now == null) continue;
					int from = out.n;
					compare(key, known.get(key), sections(now), out, biomes);
					data(now, out, from, data);
				}
			}
		}
		return new Changes(out.pos(), out.from(), out.states(), data, biomes);
	}

	/** The chunks to compare: those of the land in the boxes, or all of it. */
	static List<Long> chunks(Set<Long> land, int[][] boxes) {
		if (boxes == null) return List.copyOf(land);
		Set<Long> out = new LinkedHashSet<>();
		for (int[] b : boxes) {
			if (b == null || b.length != 4 || b[2] < b[0] || b[3] < b[1]) continue;
			// A box may be as large as it says, but is walked only while it is smaller than the land.
			long wide = (long) b[2] - b[0] + 1, deep = (long) b[3] - b[1] + 1;
			if (wide <= 4096 && deep <= 4096 && wide * deep <= 4096) {
				for (int cz = b[1]; cz <= b[3]; cz++) {
					for (int cx = b[0]; cx <= b[2]; cx++) if (land.contains(ChunkPos.pack(cx, cz))) out.add(ChunkPos.pack(cx, cz));
				}
			} else {
				for (long c : land) if (ChunkPos.getX(c) >= b[0] && ChunkPos.getX(c) <= b[2] && ChunkPos.getZ(c) >= b[1] && ChunkPos.getZ(c) <= b[3]) out.add(c);
			}
		}
		return List.copyOf(out);
	}

	/** A chunk's sections as Massif had them ({@code was}) and has them now, the blocks and biomes that differ added. */
	private void compare(long key, Map<Integer, CompoundTag> was, Map<Integer, CompoundTag> is, LongArrays out, Map<Long, Map<Integer, Tag>> biomes) {
		int cx = ChunkPos.getX(key), cz = ChunkPos.getZ(key);
		Map<Integer, CompoundTag> keep = new HashMap<>(was);
		TreeSet<Integer> ys = new TreeSet<>(was.keySet());
		ys.addAll(is.keySet());
		int min = minSection, max = maxSection;
		for (int y : ys) {
			if (y < min || y > max) continue;
			CompoundTag a = was.get(y), b = is.get(y);
			Tag statesA = a == null ? null : a.get("block_states"), statesB = b == null ? null : b.get("block_states");
			if (!Objects.equals(statesA, statesB)) blocks(cx, y, cz, states(statesA), states(statesB), out);
			Tag biomesA = a == null ? null : a.get("biomes"), biomesB = b == null ? null : b.get("biomes");
			if (biomesA != null && biomesB != null && !biomesA.equals(biomesB)) {
				biomes.computeIfAbsent(key, k -> new HashMap<>()).put(y, biomesB);
			}
			if (b == null) keep.remove(y);
			else keep.put(y, b);
		}
		known.put(key, keep);
	}

	/** What the blocks added since {@code from} that hold data hold in Massif's chunk: a sign's text, a chest's loot table. */
	private static void data(CompoundTag chunk, LongArrays out, int from, Map<Long, CompoundTag> data) {
		Map<Long, CompoundTag> held = null;
		for (int k = from; k < out.n; k++) {
			if (!out.states[k].hasBlockEntity()) continue;
			if (held == null) {
				held = new HashMap<>();
				for (Tag t : chunk.getListOrEmpty("block_entities")) {
					if (t instanceof CompoundTag c && c.sizeInBytes() <= MOST_HELD) held.put(BlockPos.asLong(c.getIntOr("x", 0), c.getIntOr("y", 0), c.getIntOr("z", 0)), c);
				}
			}
			CompoundTag holds = held.get(out.pos[k]);
			if (holds != null) data.put(out.pos[k], holds);
		}
	}

	private RegionFileStorage storage(Path world) {
		return RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dimension, "chunk"), DimensionType.getStorageFolder(dimension, world).resolve("region"), false);
	}

	/** A chunk's sections by Y, with only what is compared: their blocks and biomes. */
	private static Map<Integer, CompoundTag> sections(CompoundTag chunk) {
		Map<Integer, CompoundTag> out = new HashMap<>();
		ListTag list = chunk.getListOrEmpty("sections");
		for (int i = 0; i < list.size(); i++) {
			CompoundTag s = list.getCompoundOrEmpty(i), kept = new CompoundTag();
			if (s.get("block_states") != null) kept.put("block_states", s.get("block_states"));
			if (s.get("biomes") != null) kept.put("biomes", s.get("biomes"));
			out.put((int) s.getByteOr("Y", (byte) 0), kept);
		}
		return out;
	}

	/** A section's blocks; air when it has none. */
	private PalettedContainer<BlockState> states(Tag tag) {
		return tag == null ? factory.createForBlockStates() : factory.blockStatesContainerCodec().parse(NbtOps.INSTANCE, tag).getOrThrow();
	}

	private static void blocks(int cx, int sy, int cz, PalettedContainer<BlockState> a, PalettedContainer<BlockState> b, LongArrays out) {
		for (int y = 0; y < 16; y++) {
			for (int z = 0; z < 16; z++) {
				for (int x = 0; x < 16; x++) {
					BlockState was = a.get(x, y, z), s = b.get(x, y, z);
					if (was != s) out.add(BlockPos.asLong((cx << 4) + x, (sy << 4) + y, (cz << 4) + z), was, s);
				}
			}
		}
	}

	/** Positions and states, growing. */
	private static final class LongArrays {
		private long[] pos = new long[1024];
		private BlockState[] from = new BlockState[1024], states = new BlockState[1024];
		private int n;

		void add(long p, BlockState was, BlockState s) {
			if (n == pos.length) {
				pos = java.util.Arrays.copyOf(pos, n * 2);
				from = java.util.Arrays.copyOf(from, n * 2);
				states = java.util.Arrays.copyOf(states, n * 2);
			}
			pos[n] = p;
			from[n] = was;
			states[n++] = s;
		}

		long[] pos() {
			return java.util.Arrays.copyOf(pos, n);
		}

		BlockState[] from() {
			return java.util.Arrays.copyOf(from, n);
		}

		BlockState[] states() {
			return java.util.Arrays.copyOf(states, n);
		}
	}
}
