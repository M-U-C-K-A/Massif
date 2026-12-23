/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.NbtUtils;
import net.minecraft.nbt.Tag;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.PalettedContainerRO;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * What the link keeps in the world's {@code massif} folder: the player's colour and the log of the changes written
 * ({@code journal.json}), with what each replaced and wrote ({@code log/<id>.nbt}) so that it can be undone and redone.
 * Changed on the server's thread; its files are written on a thread of their own, in order, so that a change is read
 * back only once written.
 */
final class Journal {
	private static final Logger LOG = LoggerFactory.getLogger("massif");
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
	private static final ExecutorService IO = Executors.newSingleThreadExecutor(r -> {
		Thread t = new Thread(r, "Massif journal");
		t.setDaemon(true);
		return t;
	});
	/** Changes kept in the log, the oldest dropped past it. */
	// shortcut: a count, not a size; cap the bytes of log/ if servers with huge changes run short of disk.
	static final int KEPT = 1000;
	/** The most a change read back weighs in memory: some 60 million blocks. */
	private static final long MOST = 1L << 30;

	/** A change written into the world. */
	static final class Entry {
		int id;
		long time;
		UUID player;
		String name, dimension;
		int blocks, chunks;
		boolean undone;
	}

	/** What outlines the changes when the player has not picked a colour. */
	static final int COLOR = 0x4FA3FF;
	int color = COLOR;
	List<Entry> log = new ArrayList<>();
	int next = 1;
	private transient Path dir;

	static Journal load(Path dir) {
		Path file = dir.resolve("journal.json");
		Journal j = null;
		try {
			j = GSON.fromJson(Files.readString(file), Journal.class);
		} catch (NoSuchFileException e) {
			// A world Massif never linked with.
		} catch (IOException | RuntimeException e) {
			// Set aside rather than written over: what can be undone is in it.
			LOG.error("Massif: {} could not be read; set aside, a new journal begins", file, e);
			try {
				Files.move(file, file.resolveSibling("journal.unreadable.json"), StandardCopyOption.REPLACE_EXISTING);
			} catch (IOException ignored) {
				// Written over at the next change, then.
			}
		}
		if (j == null) j = new Journal();
		if (j.log == null) j.log = new ArrayList<>();
		j.log.removeIf(e -> e == null || e.player == null || e.dimension == null || Identifier.tryParse(e.dimension) == null);
		j.dir = dir;
		return j;
	}

	/** Waits until every file asked for so far is written. */
	static void flush() {
		CompletableFuture.runAsync(() -> {}, IO).join();
	}

	/** A player's change logged, written to disk; the oldest dropped past {@link #KEPT}. */
	Entry add(UUID player, String name, String dimension, WorldBridge.Written w, PalettedContainerFactory factory) {
		Entry e = new Entry();
		e.id = next++;
		e.time = System.currentTimeMillis();
		e.player = player;
		e.name = name;
		e.dimension = dimension;
		e.blocks = w.blocks();
		e.chunks = w.biomesWere().size();
		log.add(e);
		Path file = file(e.id);
		IO.execute(() -> {
			try {
				Files.createDirectories(file.getParent());
				NbtIo.writeCompressed(encode(w, factory), file);
			} catch (IOException | RuntimeException x) {
				LOG.error("Massif: change {} could not be kept; it cannot be undone", e.id, x);
			}
		});
		while (log.size() > KEPT) {
			Path old = file(log.removeFirst().id);
			IO.execute(() -> {
				try {
					Files.deleteIfExists(old);
				} catch (IOException x) {
					LOG.warn("Massif: {} could not be removed", old, x);
				}
			});
		}
		save();
		return e;
	}

	/** A player's change to undo (their last still in the world) or to redo (the first undone since); null if none. */
	Entry last(UUID player, boolean redo) {
		Entry undo = null, first = null;
		for (Entry e : log) {
			if (!e.player.equals(player)) continue;
			if (!e.undone) {
				undo = e;
				first = null;
			} else if (first == null) {
				first = e;
			}
		}
		return redo ? first : undo;
	}

	/** How many of a player's changes {@link #last} would undo one by one, and redo. */
	int[] undos(UUID player) {
		int undo = 0, redo = 0;
		for (Entry e : log) {
			if (!e.player.equals(player)) continue;
			if (e.undone) {
				redo++;
			} else {
				undo++;
				redo = 0;
			}
		}
		return new int[] {undo, redo};
	}

	/** What a change replaced and wrote, read back from its file. */
	CompletableFuture<WorldBridge.Written> read(Entry e, HolderGetter<Block> blocks, PalettedContainerFactory factory) {
		Path file = file(e.id);
		return CompletableFuture.supplyAsync(() -> {
			try {
				return decode(NbtIo.readCompressed(file, NbtAccounter.create(MOST)), blocks, factory);
			} catch (IOException x) {
				throw new UncheckedIOException(x);
			}
		}, IO);
	}

	void save() {
		String json = GSON.toJson(this);
		Path file = dir.resolve("journal.json");
		IO.execute(() -> {
			try {
				Files.createDirectories(dir);
				Link.writeWhole(file, json);
			} catch (IOException x) {
				LOG.error("Massif: {} could not be written", file, x);
			}
		});
	}

	private Path file(int id) {
		return dir.resolve("log").resolve(id + ".nbt");
	}

	/** Blocks by a palette of their states; biomes by section, as the world keeps them. */
	static CompoundTag encode(WorldBridge.Written w, PalettedContainerFactory factory) {
		Map<BlockState, Integer> index = new HashMap<>();
		ListTag palette = new ListTag();
		int[] was = new int[w.blocks()], now = new int[w.blocks()];
		for (int k = 0; k < was.length; k++) {
			was[k] = index.computeIfAbsent(w.was()[k], s -> add(palette, s));
			now[k] = index.computeIfAbsent(w.now()[k], s -> add(palette, s));
		}
		ListTag biomes = new ListTag();
		w.biomesWere().forEach((chunk, sections) -> sections.forEach((y, from) -> {
			PalettedContainerRO<Holder<Biome>> to = w.biomesNow().get(chunk).get(y);
			CompoundTag b = new CompoundTag();
			b.putLong("chunk", chunk);
			b.putInt("y", y);
			b.put("was", factory.biomeContainerCodec().encodeStart(NbtOps.INSTANCE, from).getOrThrow());
			b.put("now", factory.biomeContainerCodec().encodeStart(NbtOps.INSTANCE, to).getOrThrow());
			biomes.add(b);
		}));
		CompoundTag t = new CompoundTag();
		t.putLongArray("pos", w.pos());
		t.put("palette", palette);
		t.putIntArray("was", was);
		t.putIntArray("now", now);
		t.put("biomes", biomes);
		t.put("held_were", held(w.heldWere()));
		t.put("held_now", held(w.heldNow()));
		return t;
	}

	/** What blocks of data held, by place. */
	private static ListTag held(Map<Long, CompoundTag> held) {
		ListTag out = new ListTag();
		held.forEach((at, holds) -> {
			CompoundTag c = new CompoundTag();
			c.putLong("at", at);
			c.put("holds", holds);
			out.add(c);
		});
		return out;
	}

	private static Map<Long, CompoundTag> held(CompoundTag t, String name) {
		Map<Long, CompoundTag> out = new HashMap<>();
		for (Tag x : t.getListOrEmpty(name)) if (x instanceof CompoundTag c && c.get("holds") instanceof CompoundTag h) out.put(c.getLongOr("at", 0), h);
		return out;
	}

	private static int add(ListTag palette, BlockState s) {
		palette.add(NbtUtils.writeBlockState(s));
		return palette.size() - 1;
	}

	static WorldBridge.Written decode(CompoundTag t, HolderGetter<Block> blocks, PalettedContainerFactory factory) {
		ListTag palette = t.getListOrEmpty("palette");
		BlockState[] states = new BlockState[palette.size()];
		for (int i = 0; i < states.length; i++) states[i] = NbtUtils.readBlockState(blocks, palette.getCompoundOrEmpty(i));
		long[] pos = t.getLongArray("pos").orElse(new long[0]);
		int[] was = t.getIntArray("was").orElse(new int[0]), now = t.getIntArray("now").orElse(new int[0]);
		BlockState[] from = new BlockState[pos.length], to = new BlockState[pos.length];
		if (was.length != pos.length || now.length != pos.length) throw new IllegalArgumentException("a change of " + pos.length + " blocks holds " + was.length + " and " + now.length);
		for (int k = 0; k < pos.length; k++) {
			from[k] = states[was[k]];
			to[k] = states[now[k]];
		}
		Map<Long, Map<Integer, PalettedContainerRO<Holder<Biome>>>> biomesWere = new HashMap<>(), biomesNow = new HashMap<>();
		for (Tag x : t.getListOrEmpty("biomes")) {
			if (!(x instanceof CompoundTag b)) continue;
			long chunk = b.getLongOr("chunk", 0);
			int y = b.getIntOr("y", 0);
			biomesWere.computeIfAbsent(chunk, c -> new HashMap<>()).put(y, factory.biomeContainerCodec().parse(NbtOps.INSTANCE, b.get("was")).getOrThrow());
			biomesNow.computeIfAbsent(chunk, c -> new HashMap<>()).put(y, factory.biomeContainerCodec().parse(NbtOps.INSTANCE, b.get("now")).getOrThrow());
		}
		return new WorldBridge.Written(pos, from, to, biomesWere, biomesNow, held(t, "held_were"), held(t, "held_now"));
	}
}
