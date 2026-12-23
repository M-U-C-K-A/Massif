/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import massif.mod.mixin.RegionFileStorageAccess;
import net.minecraft.world.phys.Vec3;
import net.minecraft.client.renderer.SubmitNodeCollector;
import com.mojang.blaze3d.vertex.PoseStack;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.ProcessBuilder.Redirect;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.server.IntegratedServer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.storage.LevelResource;
import net.minecraft.world.phys.AABB;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The live link between the world being played alone and Massif (see {@link MassifServer} for the world's side). G asks
 * the world for the land around the player, which the game writes as a world of its own for Massif to open (or a Massif
 * linked already moves to it); from then on each change made in Massif comes back as it is made, and is either written
 * into the world at once (Live), outlined in the player's colour and logged, or shown to the player only, outlined,
 * until Apply or Discard (Preview).
 */
public final class Bridge {
	private static final Logger LOG = LoggerFactory.getLogger("massif");
	private static final long FLASH = 3000;
	private static final ExecutorService DIFFS = Executors.newSingleThreadExecutor(r -> {
		Thread t = new Thread(r, "Massif link");
		t.setDaemon(true);
		return t;
	});

	enum Mode { LIVE, PREVIEW }

	/** What the world's side says of the player: their colour, and how many of their changes they can undo and redo. */
	record Standing(int color, int undos, int redos) {}

	/** What changed, outlined for a while in the player's colour. */
	record Flash(List<AABB> boxes, int color, long until) {}

	static Bridge current;
	/** Null until the world's side says it. */
	static Standing standing;
	static final List<Flash> flashes = new ArrayList<>();

	/** Massif, as the game launched it: told of a new request through the file while it runs. */
	// shortcut: a Massif launched before the game restarted is not known, so G launches another; look for it by its process when that matters.
	private static Process massif;
	private static Boolean pauseOnLostFocus;

	/** The world's save folder and the dimension the link is for. */
	final String world;
	final ResourceKey<Level> dimension;
	final Link link;
	private final Eye eye = new Eye();
	/** Massif's pace as last told to the world's side. */
	private int every;
	private Integer limit;
	/** The chunks Massif was sent, of the request {@code landOf}. */
	private final Set<Long> land = new HashSet<>();
	private long landOf;
	Link.Request request;
	/** The land asked of the server and not all in yet, and its request once its first chunks came (0 before). */
	boolean asking;
	private long receiving;
	private Diff diff;
	private int[] limits;
	Mode mode = Mode.LIVE;
	/** Whether the land asked for starts Massif once it is in. */
	private boolean boot;
	/** What changes in the world comes into Massif (the Sync switch): the server sends the chunks changed, written into the land Massif follows. */
	boolean sync;
	/** The last send taken, and the highest. */
	private Link.Sent last;
	long handled;
	/** The Undo presses less the Redo ones asked of Massif for this request ({@code history.json}). */
	long back;
	/** Set by {@link #step}, for the one {@link #receive} its diff arrives in: it may cross back into blocks already written for real (past the last Apply), which must then be written for real again, not previewed once more. */
	private boolean historyMove;
	/** Massif's height pack as last seen, and whether it is known yet. */
	private Height pack;
	private boolean packKnown;
	/** The height pack to put into the world, once the player asks to rejoin it; null when there is none. */
	private Height taller;
	boolean busy, rejoin;
	Component status = Component.empty();
	/** The preview: what the player sees, and what the world holds there; what its blocks hold, and its biomes, as Massif wrote them. */
	final Map<Long, BlockState> preview = new HashMap<>(), under = new HashMap<>();
	private final Map<Long, Map<Integer, Tag>> previewBiomes = new HashMap<>();
	private final Map<Long, CompoundTag> previewData = new HashMap<>();
	/** What Massif had where the preview shows something else. */
	private final Map<Long, BlockState> previewFrom = new HashMap<>();
	private List<AABB> previewBoxes = List.of();

	private Bridge(String world, ResourceKey<Level> dimension, Path dir) {
		this.world = world;
		this.dimension = dimension;
		this.link = new Link(dir);
	}

	/** The options of the Options screen. */
	static final String OPEN_MASSIF = "openMassif", IMPORT_ALWAYS = "importEveryTime";

	/** An option as set; never set, Massif opens with the menu and the land is imported once. */
	static boolean option(Minecraft mc, String name) {
		return Link.option(mc.gameDirectory.toPath().resolve("config"), name, name.equals(OPEN_MASSIF));
	}

	/**
	 * G: the link's screen. The server is asked for the land around the player the first time in a world, and Massif
	 * started on it; the options turn that off, or ask for the land on every opening, unless a preview waits.
	 */
	static void open(Minecraft mc) {
		Bridge b = here(mc);
		if (b == null) return;
		boolean start = option(mc, OPEN_MASSIF);
		if (b.preview.isEmpty() && (option(mc, IMPORT_ALWAYS) || start && b.request == null)) b.request(mc, false, start);
		Players.open(b.link.dir);
		Compat.setScreen(mc, new BridgeScreen(b));
	}

	/** The import keys: the land around the player, or all the world's, imported and Massif started on it. */
	static void importKey(Minecraft mc, boolean whole) {
		Bridge b = here(mc);
		if (b == null || b.asking || b.busy) return;
		Players.open(b.link.dir);
		b.request(mc, whole);
		mc.player.sendOverlayMessage(b.status);
	}

	/** The link for the world and dimension played, made if need be; null where there can be none. */
	static Bridge here(Minecraft mc) {
		LocalPlayer player = mc.player;
		if (player == null) return null;
		// A world of one's own only: neither a server nor another's world opened to LAN.
		if (mc.getSingleplayerServer() == null || !Net.served.getAsBoolean()) {
			player.sendOverlayMessage(Component.translatable("massif.no_server"));
			return null;
		}
		String world = worldOf(mc);
		ResourceKey<Level> dimension = player.level().dimension();
		if (current == null || !current.world.equals(world) || !current.dimension.equals(dimension)) {
			current = new Bridge(world, dimension, mc.gameDirectory.toPath().resolve("massif-link"));
		}
		return current;
	}

	/** The world played: its save folder; none on a server. */
	static String worldOf(Minecraft mc) {
		IntegratedServer server = mc.getSingleplayerServer();
		return server == null ? "" : server.getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize().toString();
	}

	static void toServer(CompoundTag m) {
		if (Net.served.getAsBoolean()) Net.toServer.accept(new Net.ToServer(m));
	}

	/** Asks the server for the land around the player, for Massif. */
	void request(Minecraft mc) {
		request(mc, false);
	}

	/** Asks the server for the land around the player, or ({@code whole}) all the world's, for Massif. */
	void request(Minecraft mc, boolean whole) {
		request(mc, whole, true);
	}

	private void request(Minecraft mc, boolean whole, boolean start) {
		if (busy || asking || mc.player == null) return;
		boot = start;
		discardPreview(mc);
		asking = true;
		receiving = 0;
		status = Component.translatable("massif.status.asking");
		CompoundTag m = Net.op("area");
		m.putBoolean("whole", whole);
		m.putBoolean("sync", sync);
		// The land Massif has already: the server sends into it only what is new or changed.
		if (request != null && Files.isDirectory(Path.of(request.world()))) m.putLong("keep", request.seq());
		toServer(m);
	}

	/** What the server says (see {@link MassifServer}), on the game's thread. */
	static void fromServer(Minecraft mc, CompoundTag m) {
		if (mc.getSingleplayerServer() == null) return;
		switch (m.getStringOr("op", "")) {
			case "state" -> {
				standing = new Standing(m.getIntOr("color", 0xFFFFFF), m.getIntOr("undos", 0), m.getIntOr("redos", 0));
				Component said = m.get("said") == null ? null : ComponentSerialization.CODEC.parse(NbtOps.INSTANCE, m.get("said")).result().orElse(null);
				if (said == null) return;
				if (current != null) current.say(mc, said);
				else if (mc.player != null) mc.player.sendOverlayMessage(said);
			}
			case "chunks" -> {
				if (current != null) current.land(mc, m);
			}
			case "synced" -> {
				if (current != null) current.synced(mc, m);
			}
			case "flash" -> flashes.add(new Flash(boxes(m.getIntArray("boxes").orElse(new int[0])), m.getIntOr("color", 0xFFFFFF), System.currentTimeMillis() + FLASH));
			default -> {}
		}
	}

	/**
	 * A batch of the land from the server, written as region files of a world for Massif ({@code world-<seq>} in the
	 * link's folder), the next asked for at once; the last done, Massif is asked to open it.
	 */
	private void land(Minecraft mc, CompoundTag m) {
		long seq = m.getLongOr("seq", 0);
		if (!asking || (receiving != 0 && receiving != seq) || mc.level == null) return;
		receiving = seq;
		int sent = m.getIntOr("sent", 0), total = m.getIntOr("total", 0);
		boolean done = sent >= total;
		if (!done) {
			CompoundTag more = Net.op("more");
			more.putLong("seq", seq);
			toServer(more);
		}
		status = Component.translatable("massif.status.receiving", sent, total);
		ResourceKey<Level> dim = ResourceKey.create(Registries.DIMENSION, Identifier.parse(m.getStringOr("dimension", "minecraft:overworld")));
		int[] area = m.getIntArray("area").orElse(new int[4]);
		long[] at = m.getLongArray("at").orElse(new long[0]);
		if (landOf != seq) land.clear();
		landOf = seq;
		for (long c : at) land.add(c);
		ListTag chunks = m.getListOrEmpty("chunks");
		Path world = link.dir.resolve("world-" + seq);
		ClientLevel level = mc.level;
		int minY = level.getMinY(), height = level.getHeight(), min = level.getMinSectionY(), max = level.getMaxSectionY();
		String name = mc.getSingleplayerServer().getWorldData().getLevelName();
		PalettedContainerFactory factory = PalettedContainerFactory.create(level.registryAccess());
		Path region = DimensionType.getStorageFolder(dim, world).resolve("region");
		CompletableFuture.runAsync(() -> {
			try {
				Files.createDirectories(region);
				try (RegionFileStorage storage = RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dim, "chunk"), region, false)) {
					for (int k = 0; k < chunks.size() && k < at.length; k++) ((RegionFileStorageAccess) (Object) storage).massif$write(ChunkPos.unpack(at[k]), chunks.getCompoundOrEmpty(k));
				}
				if (done) WorldBridge.levelDat(world, name, dim, minY, height);
				link.progress(seq, sent, total, done);
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((v, error) -> {
			if (error != null) {
				asking = false;
				fail(error);
				return;
			}
			if (!done || receiving != seq) return;
			Link.Request r = new Link.Request(seq, world.toString(), dim.identifier().getPath(), area, SharedConstants.getCurrentVersion().name());
			try {
				link.write(r);
			} catch (IOException e) {
				asking = false;
				fail(e);
				return;
			}
			asking = false;
			// Whole world asked again: the new and changed chunks went into the land Massif follows, its sends go on.
			if (request != null && request.seq() == seq && diff != null) {
				request = r;
				diff.land(Set.copyOf(land));
				status = Component.translatable("massif.status.refreshed", total);
				if (boot && (massif == null || !massif.isAlive())) launch(mc);
				return;
			}
			request = r;
			diff = new Diff(factory, dim, Set.copyOf(land), min, max);
			limits = new int[] {min, max};
			last = null;
			handled = 0;
			back = 0;
			packKnown = false;
			taller = null;
			rejoin = false;
			if (boot) launch(mc);
			else status = Component.translatable(massif != null && massif.isAlive() ? "massif.status.asked" : "massif.status.imported");
		}, mc);
	}

	/** The Sync switch: what changes in the world comes into Massif, or no longer. */
	void sync(boolean on) {
		sync = on;
		CompoundTag m = Net.op("sync");
		m.putBoolean("on", on);
		toServer(m);
	}

	/**
	 * Chunks the world changed since the last beat (see {@code MassifServer.heartbeat}), written into the land Massif
	 * follows ({@code world-<seq>}): Massif reads them again into its map (see {@code game_sync.rs}).
	 */
	private void synced(Minecraft mc, CompoundTag m) {
		long seq = m.getLongOr("seq", 0);
		if (request == null || request.seq() != seq || !sync) return;
		long[] at = m.getLongArray("at").orElse(new long[0]);
		ListTag chunks = m.getListOrEmpty("chunks");
		// The last of Massif's sends the world had whole then: Massif leaves out a chunk older than what it sent it since.
		long upTo = m.getLongOr("n", -1);
		Path region = DimensionType.getStorageFolder(dimension, Path.of(request.world())).resolve("region");
		CompletableFuture.runAsync(() -> {
			try (RegionFileStorage storage = RegionFileStorageAccess.massif$open(new RegionStorageInfo("massif", dimension, "chunk"), region, false)) {
				for (int k = 0; k < chunks.size() && k < at.length; k++) {
					CompoundTag chunk = chunks.getCompoundOrEmpty(k);
					if (upTo >= 0) chunk.putLong("MassifSend", upTo);
					((RegionFileStorageAccess) (Object) storage).massif$write(ChunkPos.unpack(at[k]), chunk);
				}
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((v, error) -> {
			if (error != null) fail(error);
			else status = Component.translatable("massif.status.synced", at.length);
		}, mc);
	}

	/** Massif opened on the request, unless it runs already (it sees the request change). */
	void launch(Minecraft mc) {
		if (request == null) return;
		if (massif != null && massif.isAlive()) {
			status = Component.translatable("massif.status.asked");
			return;
		}
		Path exe = Link.massif(mc.gameDirectory.toPath().resolve("config"));
		if (exe == null) {
			status = Component.translatable("massif.status.no_massif");
			return;
		}
		try {
			massif = new ProcessBuilder(exe.toString(), link.requestFile().toString()).directory(exe.getParent().toFile()).redirectErrorStream(true).redirectOutput(Redirect.DISCARD).start();
			status = Component.translatable("massif.status.opening");
		} catch (IOException e) {
			fail(e);
		}
	}

	/** Massif's eye, each frame while linked. */
	static void eyes(Minecraft mc, Vec3 cam, PoseStack pose, SubmitNodeCollector nodes) {
		if (mc.level == null) return;
		if (current != null && current.request != null) current.eye.draw(mc, cam, pose, nodes);
	}

	static void tickAll(Minecraft mc) {
		if (mc.level == null) {
			// At the title screen: the player's own pause setting again.
			if (pauseOnLostFocus != null) mc.options.pauseOnLostFocus = pauseOnLostFocus;
			pauseOnLostFocus = null;
			Players.gone();
			return;
		}
		highlight();
		Players.ticked(mc);
		if (current != null && mc.getSingleplayerServer() != null) current.tick(mc);
	}

	private void tick(Minecraft mc) {
		// Cancelled in Massif: the server is asked for no more; what came is kept, and asked for again only if missing.
		if (asking && receiving != 0 && link.cancelled(receiving)) {
			asking = false;
			say(mc, Component.translatable("massif.status.cancelled"));
		}
		if (request == null) return;
		// The game keeps running beside Massif's window, so that its changes show as they are made.
		if (pauseOnLostFocus == null) {
			pauseOnLostFocus = mc.options.pauseOnLostFocus;
			mc.options.pauseOnLostFocus = false;
		}
		if (!previewBoxes.isEmpty()) draw(previewBoxes, color(), 1);
		Link.View view = link.view();
		eye.set(view, mc.player.getName().getString(), color());
		pace(view);
		int[] to = link.teleport();
		if (to != null) {
			CompoundTag tp = Net.op("teleport");
			tp.putInt("x", to[0]);
			tp.putInt("z", to[1]);
			toServer(tp);
		}
		if (busy || !worldOf(mc).equals(world) || !mc.level.dimension().equals(dimension)) return;
		int[] now = {mc.level.getMinSectionY(), mc.level.getMaxSectionY()};
		if (now[0] != limits[0] || now[1] != limits[1]) {
			// Rejoined with Massif's height: what was held back past the old limits comes now.
			limits = now;
			diff.limits(now[0], now[1]);
			if (last != null) {
				receive(mc, null);
				return;
			}
		}
		Link.Sent sent = link.sent();
		if (sent != null && sent.seq() == request.seq() && sent.n() > handled) {
			// Each send in turn: a send holds only what changed since the one before.
			Link.Sent next = sent.n() == handled + 1 ? sent : link.sent(request.seq(), handled + 1);
			receive(mc, next != null ? next : sent);
		}
	}

	/** Massif's pace for what changes in the world and comes back to it, told to the world's side when it changes. */
	private void pace(Link.View view) {
		if (view == null || view.limit() == null || view.every() == every && view.limit().equals(limit)) return;
		every = view.every();
		limit = view.limit();
		CompoundTag m = Net.op("pace");
		m.putInt("every", every);
		m.putInt("limit", limit);
		toServer(m);
	}

	/** A send taken, or ({@code sent} null) what the sends held past the world's old limits. */
	private void receive(Minecraft mc, Link.Sent sent) {
		busy = true;
		if (sent != null) {
			last = sent;
			handled = Math.max(handled, sent.n());
		}
		Link.Sent of = last;
		Diff d = diff;
		CompletableFuture.supplyAsync(() -> {
			try {
				long t = System.nanoTime();
				Diff.Changes changes = sent == null ? d.again() : d.next(sent);
				LOG.info("Massif send {}: {} blocks, biomes of {} chunks changed, found in {} ms", of.n(), changes.blocks(), changes.biomes().size(), (System.nanoTime() - t) / 1_000_000);
				return changes;
			} catch (IOException e) {
				throw new UncheckedIOException(e);
			}
		}, DIFFS).whenCompleteAsync((changes, error) -> {
			busy = false;
			if (error != null) {
				fail(error);
				return;
			}
			height(mc, of);
			// An Undo/Redo past the last Apply reaches blocks already written for real, with nothing left in the preview
			// to unwind: write it for real again, the same as Live, rather than opening a fresh, never-applied preview.
			boolean applied = historyMove && preview.isEmpty() && previewBiomes.isEmpty();
			historyMove = false;
			if (mode == Mode.PREVIEW && !applied) {
				if (!changes.isEmpty()) addPreview(mc, changes);
			} else {
				// Even with nothing to write: the server then knows the world has this send (see MassifServer.written).
				send(changes, of.n());
			}
		}, mc);
	}

	/** A change for the server to write and log, in parts of {@link Diff#PART} blocks that it logs as one: Massif's sends up to {@code upTo} once written. */
	private void send(Diff.Changes c, long upTo) {
		Diff.writes(c, request.seq(), upTo).forEach(Bridge::toServer);
	}

	/** Shown to the player only: the world keeps its blocks until Apply. */
	private void addPreview(Minecraft mc, Diff.Changes changes) {
		ClientLevel level = mc.level;
		BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
		for (int k = 0; k < changes.blocks(); k++) {
			long at = changes.pos()[k];
			BlockState to = changes.state()[k];
			p.set(at);
			BlockState held = under.containsKey(at) ? under.get(at) : level.getBlockState(p);
			previewFrom.putIfAbsent(at, changes.from()[k]);
			// Massif has there what it had: the world's own again.
			if (previewFrom.get(at) == to) to = held;
			if (held == to) {
				preview.remove(at);
				under.remove(at);
				previewData.remove(at);
				previewFrom.remove(at);
			} else {
				under.putIfAbsent(at, held);
				preview.put(at, to);
				CompoundTag holds = changes.data().get(at);
				if (holds != null) previewData.put(at, holds);
				else previewData.remove(at);
			}
			if (level.hasChunk(p.getX() >> 4, p.getZ() >> 4)) level.setBlock(p, to, WorldBridge.FLAGS);
		}
		changes.biomes().forEach((chunk, sections) -> previewBiomes.computeIfAbsent(chunk, c -> new HashMap<>()).putAll(sections));
		previewBoxes = boxes(WorldBridge.boxes(preview.keySet().stream().mapToLong(Long::longValue).toArray()));
		say(mc, Component.translatable("massif.status.preview", preview.size()));
	}

	/** The preview written into the world, as one change. */
	void applyPreview(Minecraft mc) {
		if (busy || request == null || (preview.isEmpty() && previewBiomes.isEmpty())) return;
		long[] pos = new long[preview.size()];
		BlockState[] state = new BlockState[pos.length], from = new BlockState[pos.length];
		int k = 0;
		for (Map.Entry<Long, BlockState> e : preview.entrySet()) {
			pos[k] = e.getKey();
			from[k] = previewFrom.get(e.getKey());
			state[k++] = e.getValue();
		}
		send(new Diff.Changes(pos, from, state, new HashMap<>(previewData), new HashMap<>(previewBiomes)), handled);
		preview.clear();
		under.clear();
		previewBiomes.clear();
		previewData.clear();
		previewFrom.clear();
		previewBoxes = List.of();
	}

	/** The world shown again as it is. */
	void discardPreview(Minecraft mc) {
		ClientLevel level = mc.level;
		BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
		if (level != null) {
			under.forEach((at, state) -> {
				p.set(at);
				if (level.hasChunk(p.getX() >> 4, p.getZ() >> 4)) level.setBlock(p, state, WorldBridge.FLAGS);
			});
		}
		preview.clear();
		under.clear();
		previewBiomes.clear();
		previewData.clear();
		previewFrom.clear();
		previewBoxes = List.of();
	}

	void mode(Minecraft mc, Mode to) {
		mode = to;
		// An Undo asked of Massif and not answered yet must not have the next send written in Preview.
		historyMove = false;
		if (to == Mode.LIVE) applyPreview(mc);
	}

	/** Massif is open on this request: it says where it looks. */
	boolean massifOpen() {
		return request != null && link.view() != null;
	}

	/**
	 * Takes back the player's last change. With Massif open, in Massif, whose map then comes into the world as any
	 * change, so that both keep the same history; with Massif closed, the server puts back what their last change in
	 * its log replaced.
	 */
	void undo(Minecraft mc) {
		if (massifOpen()) step(mc, 1);
		else fromLog("undo");
	}

	/** Makes the player's change undone again, in Massif while it is open, from the server's log once it is closed. */
	void redo(Minecraft mc) {
		if (massifOpen()) step(mc, -1);
		else fromLog("redo");
	}

	private static void fromLog(String op) {
		toServer(Net.op(op));
	}

	/** Massif's history stepped back ({@code by} 1) or forward (-1). */
	private void step(Minecraft mc, int by) {
		try {
			link.history(request.seq(), back + by);
			back += by;
			historyMove = true;
			say(mc, Component.translatable(by > 0 ? "massif.status.undo_asked" : "massif.status.redo_asked"));
		} catch (IOException e) {
			fail(e);
		}
	}

	/** A height pack as Massif writes it: its two files, and the build limits they give. */
	record Height(String meta, String type, int minY, int height) {
		static final String META = "pack.mcmeta", TYPE = "data/minecraft/dimension_type/overworld.json";

		/** The one of an export; null when it has none, or not one the game would take. */
		static Height of(Path export) throws IOException {
			Path pack = export.resolve("datapacks/massif_build_limits");
			if (!Files.isRegularFile(pack.resolve(META)) || !Files.isRegularFile(pack.resolve(TYPE))) return null;
			String meta = Link.text(pack.resolve(META), 64 << 10), type = Link.text(pack.resolve(TYPE), 1 << 20);
			try {
				if (!JsonParser.parseString(meta).isJsonObject()) return null;
				JsonObject o = JsonParser.parseString(type).getAsJsonObject();
				int minY = o.get("min_y").getAsInt(), height = o.get("height").getAsInt();
				// The game's own bounds of a dimension.
				if ((minY & 15) != 0 || (height & 15) != 0 || minY < -2032 || height < 16 || height > 4064 || minY + height > 2032) return null;
				return new Height(meta, type, minY, height);
			} catch (RuntimeException e) {
				return null;
			}
		}

		/** Put into a world's data packs: these two files and no other. */
		void write(Path world) throws IOException {
			Path pack = world.resolve("datapacks").resolve("massif_build_limits");
			Files.createDirectories(pack.resolve(TYPE).getParent());
			Link.writeWhole(pack.resolve(META), meta);
			Link.writeWhole(pack.resolve(TYPE), type);
		}
	}

	/**
	 * Massif's world height, when its map grew past the world's: its data pack is put into the world once the player asks
	 * to rejoin it, not before. A map lower than the world leaves the world's height: what stands above would be lost.
	 */
	private void height(Minecraft mc, Link.Sent sent) {
		if (!dimension.equals(Level.OVERWORLD) || mc.level == null) return;
		try {
			if (!packKnown) {
				pack = Height.of(sent.base() != null ? sent.base() : sent.sent());
				packKnown = true;
			}
			Height now = Height.of(sent.sent());
			if (java.util.Objects.equals(now, pack)) return;
			pack = now;
			int minY = mc.level.getMinY(), height = mc.level.getHeight();
			boolean grown = now != null && (now.minY < minY || now.minY + now.height > minY + height) && now.minY <= minY && now.minY + now.height >= minY + height;
			taller = grown ? now : null;
			rejoin = grown;
			if (grown) status = Component.translatable("massif.status.height");
		} catch (IOException e) {
			fail(e);
		}
	}

	/** Leaves the world and opens it again, so that it takes Massif's height. */
	void rejoin(Minecraft mc) {
		if (taller == null || !worldOf(mc).equals(world)) return;
		try {
			taller.write(Path.of(world));
		} catch (IOException e) {
			fail(e);
			return;
		}
		taller = null;
		rejoin = false;
		String save = Path.of(world).getFileName().toString();
		mc.disconnectWithSavingScreen();
		mc.createWorldOpenFlows().openWorld(save, () -> Compat.setScreen(mc, new TitleScreen()));
	}

	/** The boxes {@link WorldBridge#boxes} gives, as the game draws them. */
	static List<AABB> boxes(int[] b) {
		List<AABB> out = new ArrayList<>(b.length / 6);
		for (int i = 0; i + 5 < b.length; i += 6) out.add(new AABB(b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5]));
		return out;
	}

	/** The player's colour. */
	static int color() {
		return standing != null ? standing.color() : Journal.COLOR;
	}

	/** What changed, fading. */
	private static void highlight() {
		long now = System.currentTimeMillis();
		flashes.removeIf(f -> f.until() < now);
		for (Flash f : flashes) draw(f.boxes(), f.color(), (f.until() - now) / (float) FLASH);
	}

	private static void draw(List<AABB> boxes, int color, float a) {
		// Filled only when few: a large change outlined, not hidden behind a wall of colour.
		int stroke = (Math.round(a * 0xE0) << 24) | color;
		GizmoStyle style = boxes.size() > 64 ? GizmoStyle.stroke(stroke, 1) : GizmoStyle.strokeAndFill(stroke, 2, (Math.round(a * 0x50) << 24) | color);
		for (AABB b : boxes) Gizmos.cuboid(b, style);
	}

	/** Leaving a world: what the server said goes with it. */
	static void disconnected() {
		standing = null;
		flashes.clear();
	}

	private void say(Minecraft mc, Component text) {
		status = text;
		if (mc.player != null && Compat.screen(mc) == null) mc.player.sendOverlayMessage(text);
	}

	private void fail(Throwable error) {
		Throwable cause = error.getCause() != null ? error.getCause() : error;
		LOG.error("Massif link", cause);
		status = Component.translatable("massif.status.failed", String.valueOf(cause.getMessage()));
	}
}
