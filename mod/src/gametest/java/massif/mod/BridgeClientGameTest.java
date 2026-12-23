/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.UncheckedIOException;
import java.net.InetAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import net.fabricmc.fabric.api.client.gametest.v1.FabricClientGameTest;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestServerContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.fabricmc.fabric.api.client.gametest.v1.world.TestWorldSave;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.QuartPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.PalettedContainerRO;
import net.minecraft.world.level.chunk.storage.RegionFileStorage;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.chunk.storage.SerializableChunkData;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.levelgen.Heightmap;

/**
 * The link with Massif end to end in a real client, in a world played alone, Massif's sends written by the game itself as
 * Massif writes them (whole region files of the land around the player): G gets the land from the world as a world for
 * Massif; a tower of gold and a desert come in Live, are written into the world and logged, undone and redone from the log,
 * then a pillar of diamond comes in Preview, seen by the player only, then applied. With {@code MASSIF_CLI} (and
 * {@code MASSIF_JAR}, the game's own), Massif itself then imports the land and sends it back: as it is, with a desert
 * pyramid it builds, and as it was. Screenshots of each step go to the run folder.
 */
public class BridgeClientGameTest implements FabricClientGameTest {
	@Override
	public void runTest(ClientGameTestContext ctx) {
		TestWorldSave save;
		final BlockPos foot;
		try (TestSingleplayerContext sp = ctx.worldBuilder().create()) {
			sp.getConnection().waitForChunksRender();
			ctx.getInput().pressKey(MassifClient.GOD_VIEW);
			ctx.waitForScreen(BridgeScreen.class);
			ctx.waitFor(mc -> Bridge.current != null && Bridge.current.request != null, 1200);
			ctx.takeScreenshot("massif-1-link");
			Link.Request request = ctx.computeOnClient(mc -> Bridge.current.request);
			Path dir = ctx.computeOnClient(mc -> Bridge.current.link.dir);
			land(request);
			BlockPos near = ctx.computeOnClient(mc -> mc.player.blockPosition().offset(6, 0, 6));
			Path base = dir.resolve("base-" + request.seq()), sent1 = dir.resolve("sent-" + request.seq() + "-1"), sent2 = dir.resolve("sent-" + request.seq() + "-2");

			// Massif's first send: the land with a tower of gold and its section a desert.
			foot = sp.getServer().computeOnServer(server -> {
				ServerLevel level = server.overworld();
				BlockPos at = level.getHeightmapPos(Heightmap.Types.WORLD_SURFACE, near);
				export(level, base, at);
				Holder<Biome> desert = server.registryAccess().lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.DESERT);
				LevelChunk chunk = level.getChunkAt(at);
				int sy = SectionPos.blockToSectionCoord(at.getY());
				PalettedContainerRO<Holder<Biome>> was = WorldBridge.biomesOf(level, at);
				for (int y = 0; y < 5; y++) level.setBlock(at.above(y), Blocks.GOLD_BLOCK.defaultBlockState(), WorldBridge.FLAGS);
				chunk.fillBiomesFromNoise((x, y, z) -> QuartPos.toSection(y) == sy ? desert : chunk.getNoiseBiome(x, y, z));
				export(level, sent1, at);
				// The world as it was: only the link writes the tower.
				for (int y = 0; y < 5; y++) level.setBlock(at.above(y), Blocks.AIR.defaultBlockState(), WorldBridge.FLAGS);
				WorldBridge.biomes(level, Map.of(ChunkPos.pack(at), Map.of(sy, was)));
				return at;
			});
			tell(dir, request.seq(), 1, base, sent1);
			sp.getServer().waitFor(server -> MassifServer.journal.log.size() == 1, 1200);
			sp.getServer().runOnServer(server -> {
				ServerLevel level = server.overworld();
				for (int y = 0; y < 5; y++) if (!level.getBlockState(foot.above(y)).is(Blocks.GOLD_BLOCK)) throw new AssertionError("no gold at " + foot.above(y) + ": " + level.getBlockState(foot.above(y)));
				if (!level.getBiome(foot).is(Biomes.DESERT)) throw new AssertionError("the biome is " + level.getBiome(foot) + ", not the desert");
				Journal.Entry e = MassifServer.journal.log.getLast();
				if (e.blocks != 5 || e.chunks != 1) throw new AssertionError("the log has " + e.blocks + " blocks and " + e.chunks + " chunks of biomes, not the tower's 5 and 1");
			});
			ctx.waitFor(mc -> Bridge.standing != null && Bridge.standing.undos() == 1, 200);
			ctx.runOnClient(mc -> mc.gui.setScreen(null));
			players(ctx, dir);
			ctx.getInput().lookAt(foot.above(2));
			ctx.waitTicks(4);
			ctx.takeScreenshot("massif-2-live");

			// Massif open (it says where it looks): Undo and Redo step its history, and the world waits for its send.
			Path view = dir.resolve("view.json");
			write(view, "{\"eye\": [0, 100, 0], \"target\": [0, 64, 0], \"area\": null}");
			ctx.runOnClient(mc -> Bridge.current.undo(mc));
			ctx.runOnClient(mc -> Bridge.current.undo(mc));
			ctx.runOnClient(mc -> Bridge.current.redo(mc));
			String asked = read(dir.resolve("history.json")).replaceAll("\\s", "");
			if (!asked.equals("{\"seq\":" + request.seq() + ",\"back\":1}")) throw new AssertionError("Massif was asked " + asked);
			sp.getServer().runOnServer(server -> {
				if (!server.overworld().getBlockState(foot).is(Blocks.GOLD_BLOCK)) throw new AssertionError("an undo for Massif changed the world itself");
			});
			// Massif closed: the player's last change is put back from the server's log, then written again.
			write(view, "");
			ctx.runOnClient(mc -> Bridge.current.undo(mc));
			ctx.waitFor(mc -> Bridge.standing.undos() == 0 && Bridge.standing.redos() == 1, 1200);
			sp.getServer().runOnServer(server -> {
				ServerLevel level = server.overworld();
				if (!level.getBlockState(foot).isAir()) throw new AssertionError("undo left " + level.getBlockState(foot));
				if (level.getBiome(foot).is(Biomes.DESERT)) throw new AssertionError("undo left the desert");
			});
			ctx.runOnClient(mc -> Bridge.current.redo(mc));
			ctx.waitFor(mc -> Bridge.standing.undos() == 1 && Bridge.standing.redos() == 0, 1200);
			sp.getServer().runOnServer(server -> {
				if (!server.overworld().getBlockState(foot.above(4)).is(Blocks.GOLD_BLOCK)) throw new AssertionError("redo left " + server.overworld().getBlockState(foot.above(4)));
			});
			ctx.runOnClient(mc -> Bridge.current.undo(mc));
			ctx.waitFor(mc -> Bridge.standing.undos() == 0, 1200);

			// Massif's second send, in Preview: the tower gone again, a pillar of diamond beside it.
			ctx.runOnClient(mc -> Bridge.current.mode(mc, Bridge.Mode.PREVIEW));
			BlockPos pillar = foot.east(3);
			sp.getServer().runOnServer(server -> {
				ServerLevel level = server.overworld();
				for (int y = 0; y < 3; y++) level.setBlock(pillar.above(y), Blocks.DIAMOND_BLOCK.defaultBlockState(), WorldBridge.FLAGS);
				export(level, sent2, foot);
				for (int y = 0; y < 3; y++) level.setBlock(pillar.above(y), Blocks.AIR.defaultBlockState(), WorldBridge.FLAGS);
			});
			tell(dir, request.seq(), 2, base, sent2);
			ctx.waitFor(mc -> !Bridge.current.busy && Bridge.current.preview.size() == 3, 1200);
			ctx.waitTicks(4);
			if (!ctx.computeOnClient(mc -> mc.level.getBlockState(pillar).is(Blocks.DIAMOND_BLOCK))) throw new AssertionError("the player does not see the preview");
			sp.getServer().runOnServer(server -> {
				if (!server.overworld().getBlockState(pillar).isAir()) throw new AssertionError("the preview reached the world");
			});
			ctx.getInput().lookAt(pillar.above());
			ctx.waitTicks(4);
			ctx.takeScreenshot("massif-3-preview");

			ctx.runOnClient(mc -> Bridge.current.applyPreview(mc));
			sp.getServer().waitFor(server -> MassifServer.journal.log.size() == 2, 1200);
			sp.getServer().runOnServer(server -> {
				ServerLevel level = server.overworld();
				for (int y = 0; y < 3; y++) if (!level.getBlockState(pillar.above(y)).is(Blocks.DIAMOND_BLOCK)) throw new AssertionError("apply left " + level.getBlockState(pillar.above(y)));
				// The preview took the tower's section back from the desert: its change holds biomes.
				if (MassifServer.journal.log.getLast().chunks == 0) throw new AssertionError("the applied preview kept no biomes to undo");
			});
			ctx.waitTicks(4);
			ctx.takeScreenshot("massif-4-applied");

			// A large change written straight into the sections: the same blocks as through the level, its heightmaps and light kept, in a fraction of the time.
			sp.getServer().runOnServer(server -> {
				ServerLevel level = server.overworld();
				int y0 = Math.max(level.getMinY(), foot.getY() - 40), y1 = y0 + 60;
				java.util.List<Long> at = new java.util.ArrayList<>();
				for (int x = 40; x < 104; x++) for (int z = -32; z < 32; z++) for (int y = y0; y < y1; y++) at.add(BlockPos.asLong(foot.getX() + x, y, foot.getZ() + z));
				long[] pos = at.stream().mapToLong(Long::longValue).toArray();
				long t = System.nanoTime();
				for (long q : pos) level.setBlock(BlockPos.of(q), Blocks.ANDESITE.defaultBlockState(), WorldBridge.FLAGS);
				long viaLevel = System.nanoTime() - t;
				BlockState[] deepslate = new BlockState[pos.length], air = new BlockState[pos.length];
				java.util.Arrays.fill(deepslate, Blocks.DEEPSLATE.defaultBlockState());
				java.util.Arrays.fill(air, Blocks.AIR.defaultBlockState());
				t = System.nanoTime();
				WorldBridge.Written w = WorldBridge.write(level, pos, new BlockState[pos.length], deepslate, Map.of(), Map.of(), new java.util.HashMap<>(), new java.util.HashMap<>());
				long direct = System.nanoTime() - t;
				long[] top = java.util.Arrays.stream(pos).filter(q -> BlockPos.getY(q) >= y0 + 30).toArray();
				t = System.nanoTime();
				WorldBridge.write(level, top, new BlockState[top.length], java.util.Arrays.copyOf(air, top.length), Map.of(), Map.of(), new java.util.HashMap<>(), new java.util.HashMap<>());
				long cleared = System.nanoTime() - t;
				System.out.printf("Massif bench: %d blocks through the level in %d ms, straight into the sections in %d ms; %d cleared to air (light changed) in %d ms%n", pos.length, viaLevel / 1_000_000, direct / 1_000_000, top.length, cleared / 1_000_000);
				if (w.blocks() != pos.length) throw new AssertionError(w.blocks() + " of " + pos.length + " blocks written");
				BlockPos mid = new BlockPos(foot.getX() + 72, y0 + 10, foot.getZ());
				if (!level.getBlockState(mid).is(Blocks.DEEPSLATE)) throw new AssertionError("left " + level.getBlockState(mid));
				int h = level.getHeight(Heightmap.Types.WORLD_SURFACE, mid.getX(), mid.getZ());
				if (h != y0 + 30) throw new AssertionError("the heightmap says " + h + ", not " + (y0 + 30));
			});
			ctx.waitTicks(40);
			sp.getServer().runOnServer(server -> {
				BlockPos above = new BlockPos(foot.getX() + 72, Math.max(server.overworld().getMinY(), foot.getY() - 40) + 31, foot.getZ());
				int sky = server.overworld().getBrightness(net.minecraft.world.level.LightLayer.SKY, above);
				if (sky < 14) throw new AssertionError("the sky light where the land was cleared is " + sky);
			});
			ctx.takeScreenshot("massif-4b-direct");

			// Sync on: a block changed in the game comes, with its chunk, into the land Massif follows, at the next beat.
			ctx.runOnClient(mc -> Bridge.current.sync(true));
			BlockPos placed = foot.offset(-20, 0, -20);
			Path region = DimensionType.getStorageFolder(Level.OVERWORLD, Path.of(request.world())).resolve("region").resolve("r." + (placed.getX() >> 9) + "." + (placed.getZ() >> 9) + ".mca");
			int slot = ((placed.getZ() >> 4) & 31) * 32 + ((placed.getX() >> 4) & 31);
			int before = time(region, slot);
			ctx.waitTicks(20);
			sp.getServer().runOnServer(server -> server.overworld().setBlock(placed, Blocks.EMERALD_BLOCK.defaultBlockState(), Block.UPDATE_ALL));
			ctx.waitFor(mc -> time(region, slot) > before, 200);
			try (RegionFileStorage storage = new RegionFileStorage(new RegionStorageInfo("test", Level.OVERWORLD, "chunk"), region.getParent(), false)) {
				CompoundTag chunk = storage.read(new ChunkPos(placed.getX() >> 4, placed.getZ() >> 4));
				if (chunk == null || !chunk.toString().contains("minecraft:emerald_block")) throw new AssertionError("the chunk synced has no emerald");
				// It says the last of Massif's sends the world had whole: Massif leaves out a chunk older than what it sent it.
				long handled = ctx.computeOnClient(mc -> Bridge.current.handled);
				if (chunk.getLongOr("MassifSend", -1) != handled) throw new AssertionError("the chunk synced says send " + chunk.getLongOr("MassifSend", -1) + ", not " + handled);
			} catch (IOException e) {
				throw new AssertionError(e);
			}
			// The world changing by itself (lava running down, in its scheduled ticks) is not sent: the lava poured is, once.
			BlockPos lava = new BlockPos(((foot.getX() - 36) & ~15) + 8, foot.getY() + 30, ((foot.getZ() - 36) & ~15) + 8);
			Path lavaRegion = region.resolveSibling("r." + (lava.getX() >> 9) + "." + (lava.getZ() >> 9) + ".mca");
			int lavaSlot = ((lava.getZ() >> 4) & 31) * 32 + ((lava.getX() >> 4) & 31), beforeLava = time(lavaRegion, lavaSlot);
			sp.getServer().runOnServer(server -> server.overworld().setBlock(lava, Blocks.LAVA.defaultBlockState(), Block.UPDATE_ALL));
			ctx.waitFor(mc -> time(lavaRegion, lavaSlot) > beforeLava, 200);
			int poured = time(lavaRegion, lavaSlot);
			ctx.waitTicks(160);
			sp.getServer().runOnServer(server -> {
				if (server.overworld().getBlockState(lava.below(2)).getFluidState().isEmpty()) throw new AssertionError("the lava did not run");
			});
			if (time(lavaRegion, lavaSlot) != poured) throw new AssertionError("the lava running down was sent to Massif");
			ctx.runOnClient(mc -> Bridge.current.sync(false));

			// Whole world asked twice: the second time, only the chunk changed since goes, into the same land.
			sp.getServer().runOnServer(server -> server.saveEverything(true, true, true));
			// Header times are in seconds, compared with a second's margin.
			ctx.waitTicks(60);
			long seq = ctx.computeOnClient(mc -> Bridge.current.request.seq());
			ctx.runOnClient(mc -> Bridge.current.request(mc, true));
			ctx.waitFor(mc -> !Bridge.current.asking, 1200);
			if (ctx.computeOnClient(mc -> Bridge.current.request.seq()) != seq) throw new AssertionError("Whole world made a new land rather than adding to it");
			ctx.waitTicks(60);
			BlockPos gold = foot.offset(-24, 0, -24);
			sp.getServer().runOnServer(server -> server.overworld().setBlock(gold, Blocks.GOLD_BLOCK.defaultBlockState(), Block.UPDATE_ALL));
			Path goldRegion = DimensionType.getStorageFolder(Level.OVERWORLD, Path.of(request.world())).resolve("region");
			Map<String, Integer> was = times(goldRegion);
			ctx.runOnClient(mc -> Bridge.current.request(mc, true));
			ctx.waitFor(mc -> !Bridge.current.asking, 1200);
			if (ctx.computeOnClient(mc -> Bridge.current.request.seq()) != seq) throw new AssertionError("Whole world made a new land rather than adding to it");
			Map<String, Integer> now = times(goldRegion);
			long resent = now.entrySet().stream().filter(e -> !e.getValue().equals(was.get(e.getKey()))).count();
			System.out.printf("Massif: Whole world asked again wrote %d of the land's %d chunks%n", resent, now.size());
			if (resent < 1 || resent > 16) throw new AssertionError("Whole world asked again wrote " + resent + " chunks, not the one changed");
			try (RegionFileStorage storage = new RegionFileStorage(new RegionStorageInfo("test", Level.OVERWORLD, "chunk"), goldRegion, false)) {
				CompoundTag chunk = storage.read(new ChunkPos(gold.getX() >> 4, gold.getZ() >> 4));
				if (chunk == null || !chunk.toString().contains("minecraft:gold_block")) throw new AssertionError("the chunk changed did not come into the land");
			} catch (IOException e) {
				throw new AssertionError(e);
			}

			String cli = System.getenv("MASSIF_CLI");
			if (cli != null) realMassif(ctx, sp, cli, System.getenv("MASSIF_JAR"));
			save = sp.getWorldSave();
		}

		// The world left and rejoined: the change undone is read back from the log on disk, and its biomes must go to the player by the new server's ids.
		try (TestSingleplayerContext sp = save.open()) {
			sp.getConnection().waitForChunksRender();
			ctx.waitFor(mc -> Bridge.standing != null && Bridge.standing.undos() > 0, 200);
			int undos = ctx.computeOnClient(mc -> Bridge.standing.undos());
			ctx.runOnClient(mc -> Bridge.current.undo(mc));
			ctx.waitFor(mc -> Bridge.standing.undos() == undos - 1, 1200);
			ctx.waitTicks(4);
			if (!ctx.computeOnClient(mc -> mc.level != null && mc.getConnection() != null)) throw new AssertionError("the undo after rejoining disconnected the player");
			sp.getServer().runOnServer(server -> {
				Biome there = server.overworld().getBiome(foot).value();
				if (server.registryAccess().lookupOrThrow(Registries.BIOME).getId(there) < 0) throw new AssertionError("the undo after rejoining put back a biome of the server before");
			});
		}
	}

	/** When each chunk of a folder of region files was written, by file and slot. */
	private static Map<String, Integer> times(Path dir) {
		Map<String, Integer> out = new java.util.HashMap<>();
		try (var files = Files.list(dir)) {
			for (Path f : files.toList()) {
				for (int i = 0; i < 1024; i++) {
					int t = time(f, i);
					if (t != 0) out.put(f.getFileName() + ":" + i, t);
				}
			}
		} catch (IOException e) {
			throw new AssertionError(e);
		}
		return out;
	}

	/** When a region file says its chunk {@code slot} was last written, in seconds; 0 when the file is not there yet. */
	private static int time(Path region, int slot) {
		try (var in = Files.newInputStream(region)) {
			byte[] head = in.readNBytes(8192);
			return head.length < 8192 ? 0 : java.nio.ByteBuffer.wrap(head).getInt(4096 + slot * 4);
		} catch (IOException e) {
			return 0;
		}
	}

	/** Massif sees the player live: a frame on the socket, with the player standing, all of their model, and their skin beside. */
	private static void players(ClientGameTestContext ctx, Path dir) {
		String[] told = read(dir.resolve("players.port")).split("\n");
		int port = Integer.parseInt(told[0]);
		// Another program of the computer, which does not know the token, is told nothing.
		try (Socket socket = new Socket(InetAddress.getLoopbackAddress(), port)) {
			socket.setSoTimeout(10_000);
			socket.getOutputStream().write(("0".repeat(told[1].length()) + "\n").getBytes(StandardCharsets.US_ASCII));
			ctx.waitTicks(5);
			if (socket.getInputStream().read() != -1) throw new AssertionError("the players are told to who has not the token");
		} catch (java.net.SocketException e) {
			// Closed on it.
		} catch (IOException e) {
			throw new UncheckedIOException(e);
		}
		try (Socket socket = new Socket(InetAddress.getLoopbackAddress(), port)) {
			socket.setSoTimeout(10_000);
			socket.getOutputStream().write((told[1] + "\n").getBytes(StandardCharsets.US_ASCII));
			// The game runs only between the test's steps: its frames come while it waits.
			ctx.waitTicks(5);
			JsonObject frame = JsonParser.parseString(new BufferedReader(new InputStreamReader(socket.getInputStream(), StandardCharsets.UTF_8)).readLine()).getAsJsonObject();
			JsonArray players = frame.getAsJsonArray("players");
			String name = ctx.computeOnClient(mc -> mc.player.getName().getString());
			if (!frame.get("dimension").getAsString().equals("overworld") || players.size() != 1 || !players.get(0).getAsJsonObject().get("name").getAsString().equals(name)) throw new AssertionError("Massif is not sent " + name + " in the overworld: " + frame);
			JsonObject player = players.get(0).getAsJsonObject();
			JsonArray quads = player.getAsJsonArray("quads");
			// Head, body, arms and legs, with the hat, jacket, sleeves and trousers: 12 boxes of 6 faces of 4 corners of x, y, z, u, v.
			if (quads.size() != 12 * 6 * 4 * 5) throw new AssertionError(quads.size() + " numbers for the player's model, not " + 12 * 6 * 4 * 5);
			double low = Double.MAX_VALUE, high = -Double.MAX_VALUE;
			for (int i = 1; i < quads.size(); i += 5) {
				low = Math.min(low, quads.get(i).getAsDouble());
				high = Math.max(high, quads.get(i).getAsDouble());
			}
			if (low < -0.2 || low > 0.2 || high < 1.7 || high > 2.1) throw new AssertionError("the player is not standing: from " + low + " to " + high + " blocks over their feet");
			if (!Files.isRegularFile(dir.resolve("skins").resolve(player.get("skin").getAsString() + ".png"))) throw new AssertionError("no skin " + player.get("skin") + " beside the frames");
		} catch (IOException e) {
			throw new UncheckedIOException(e);
		}
	}

	/** The land the server sent: a world of its own for Massif, its region files and a level.dat with the game's height. */
	private static void land(Link.Request request) {
		Path world = Path.of(request.world());
		if (!Files.isRegularFile(world.resolve("level.dat"))) throw new AssertionError("no level.dat in " + world);
		try (var regions = Files.list(DimensionType.getStorageFolder(Level.OVERWORLD, world).resolve("region"))) {
			if (regions.noneMatch(p -> p.toString().endsWith(".mca"))) throw new AssertionError("no region file in " + world);
		} catch (IOException e) {
			throw new AssertionError(e);
		}
	}

	/**
	 * Massif's own exports (its command line, as the app writes them): the land the server sent imported, exported
	 * twice as it is (nothing must come of the second), then with a desert pyramid and a ruined portal Massif builds, which come
	 * into the world with its chest's loot, then as it was, as Undo in Massif sends it: the world holds the blocks it held.
	 */
	private static void realMassif(ClientGameTestContext ctx, TestSingleplayerContext sp, String cli, String jar) {
		ctx.runOnClient(mc -> Bridge.current.mode(mc, Bridge.Mode.LIVE));
		long before = ctx.computeOnClient(mc -> Bridge.current.request.seq());
		// A land of its own, not what is new added to the one Massif has.
		ctx.runOnClient(mc -> {
			Bridge.current.request = null;
			Bridge.current.request(mc);
		});
		ctx.waitFor(mc -> !Bridge.current.asking && Bridge.current.request != null && Bridge.current.request.seq() != before, 1200);
		Link.Request request = ctx.computeOnClient(mc -> Bridge.current.request);
		Path dir = ctx.computeOnClient(mc -> Bridge.current.link.dir), map = dir.resolve("test.massif"), built = dir.resolve("test-built.massif");
		Path base = dir.resolve("base-" + request.seq()), same = dir.resolve("sent-" + request.seq() + "-1"), pyramid = dir.resolve("sent-" + request.seq() + "-2");
		BlockPos at = ctx.computeOnClient(mc -> mc.player.blockPosition().offset(24, 0, 0));
		int[] a = request.area();
		run(cli, "import-minecraft", request.world(), map.toString(), "--above", "keep", "--caves", "--area", a[0] + "," + a[1] + "," + a[2] + "," + a[3]);
		run(cli, "export", map.toString(), base.toString(), "--version", request.version(), "--overwrite");
		run(cli, "export", map.toString(), same.toString(), "--version", request.version(), "--overwrite");
		int changes = changes(sp);
		tell(dir, request.seq(), 1, base, same);
		ctx.waitFor(mc -> !Bridge.current.busy && Bridge.current.handled == 1, 2400);
		sp.getConnection().waitForServerboundPackets();
		ctx.waitTicks(2);
		String status = ctx.computeOnClient(mc -> Bridge.current.status.getString());
		if (status.startsWith("Failed")) throw new AssertionError(status);
		if (changes(sp) != changes) throw new AssertionError("Massif's map exported as it was changed the world: " + status);
		if (jar == null) return;
		int[] box = {at.getX() - 40, sp.getServer().computeOnServer(s -> s.overworld().getMinY()), at.getZ() - 40, at.getX() + 40, at.getY() + 50, at.getZ() + 40};
		// Grass dies by itself under what stands on it: the game's doing, not a block Massif sent, nor one it takes back.
		sp.getServer().runCommand("gamerule random_tick_speed 0");
		BlockState[] was = blocks(sp, box);
		run(cli, "structure", map.toString(), built.toString(), "desert_pyramid", String.valueOf(at.getX()), String.valueOf(at.getZ()), "--jar", jar);
		// The pyramid's chests are under the bottom of a flat world: a portal's is on the ground.
		run(cli, "structure", built.toString(), built.toString(), "ruined_portal", String.valueOf(at.getX()), String.valueOf(at.getZ() + 26), "--jar", jar);
		run(cli, "export", built.toString(), pyramid.toString(), "--version", request.version(), "--overwrite");
		tell(dir, request.seq(), 2, base, pyramid);
		sp.getServer().waitFor(server -> MassifServer.journal.log.size() > changes, 2400);
		int blocks = sp.getServer().computeOnServer(server -> MassifServer.journal.log.getLast().blocks);
		if (blocks < 500) throw new AssertionError("Massif's structures wrote " + blocks + " blocks: " + ctx.computeOnClient(mc -> Bridge.current.status.getString()));
		ctx.getInput().lookAt(at.above(8));
		sp.getConnection().waitForChunksRender();
		ctx.takeScreenshot("massif-5-real-massif");
		int chests = sp.getServer().computeOnServer(server -> {
			int n = 0;
			for (int cx = box[0] >> 4; cx <= box[3] >> 4; cx++) for (int cz = box[2] >> 4; cz <= box[5] >> 4; cz++) {
				for (var held : server.overworld().getChunk(cx, cz).getBlockEntities().values()) if (held.saveWithFullMetadata(server.registryAccess()).getStringOr("LootTable", "").contains("ruined_portal")) n++;
			}
			return n;
		});
		if (chests != 1) throw new AssertionError(chests + " chests have the loot of the portal's");
		BlockState[] stood = blocks(sp, box);
		// Undone in Massif: the map as it was comes as any change.
		Path undone = dir.resolve("sent-" + request.seq() + "-3");
		run(cli, "export", map.toString(), undone.toString(), "--version", request.version(), "--overwrite");
		int logged = changes(sp);
		tell(dir, request.seq(), 3, base, undone);
		sp.getServer().waitFor(server -> MassifServer.journal.log.size() > logged, 2400);
		ctx.waitTicks(5);
		BlockState[] now = blocks(sp, box);
		int changed = 0, left = 0;
		String first = "";
		for (int k = 0; k < was.length; k++) {
			if (stood[k] != was[k]) changed++;
			if (now[k] != was[k] && stood[k] != was[k]) {
				left++;
				if (first.isEmpty()) first = was[k] + " is " + now[k];
			}
		}
		System.out.printf("Massif: its structures changed %d blocks of the world, undone in Massif left %d%n", changed, left);
		if (changed < 500 || left != 0) throw new AssertionError(left + " of its structures' " + changed + " blocks did not come back: " + first);
	}

	/** The world's blocks in a box, {@code x0, y0, z0, x1, y1, z1}. */
	private static BlockState[] blocks(TestSingleplayerContext sp, int[] b) {
		return sp.getServer().computeOnServer(server -> {
			BlockState[] out = new BlockState[(b[3] - b[0]) * (b[4] - b[1]) * (b[5] - b[2])];
			BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
			int i = 0;
			for (int x = b[0]; x < b[3]; x++) for (int z = b[2]; z < b[5]; z++) for (int y = b[1]; y < b[4]; y++) out[i++] = server.overworld().getBlockState(p.set(x, y, z));
			return out;
		});
	}

	private static int changes(TestSingleplayerContext sp) {
		TestServerContext server = sp.getServer();
		return server.computeOnServer(s -> MassifServer.journal.log.size());
	}

	private static void run(String... command) {
		try {
			Process p = new ProcessBuilder(command).redirectErrorStream(true).start();
			String out = new String(p.getInputStream().readAllBytes());
			if (p.waitFor() != 0) throw new AssertionError(String.join(" ", command) + " failed:\n" + out);
		} catch (IOException e) {
			throw new java.io.UncheckedIOException(e);
		} catch (InterruptedException e) {
			throw new AssertionError(e);
		}
	}

	/** The 3 × 3 chunks around {@code at}, written as Massif exports them: region files of a world folder. */
	private static void export(ServerLevel level, Path world, BlockPos at) {
		try {
			write(level, DimensionType.getStorageFolder(Level.OVERWORLD, world).resolve("region"), ChunkPos.containing(at));
		} catch (IOException e) {
			throw new java.io.UncheckedIOException(e);
		}
	}

	private static void write(ServerLevel level, Path region, ChunkPos c) throws IOException {
		Files.createDirectories(region);
		try (RegionFileStorage storage = new RegionFileStorage(new RegionStorageInfo("test", Level.OVERWORLD, "chunk"), region, true)) {
			for (int dz = -1; dz <= 1; dz++) {
				for (int dx = -1; dx <= 1; dx++) {
					LevelChunk chunk = level.getChunk(c.x() + dx, c.z() + dz);
					storage.write(chunk.getPos(), SerializableChunkData.copyOf(level, chunk).write());
				}
			}
		}
	}

	private static void tell(Path dir, long seq, long n, Path base, Path sent) {
		try {
			Link.writeWhole(dir.resolve("sent.json"), "{\"seq\": %d, \"n\": %d, \"base\": %s, \"sent\": %s}".formatted(seq, n, quote(base), quote(sent)));
		} catch (IOException e) {
			throw new AssertionError(e);
		}
	}

	private static void write(Path file, String text) {
		try {
			if (text.isEmpty()) Files.deleteIfExists(file);
			else Link.writeWhole(file, text);
		} catch (IOException e) {
			throw new AssertionError(e);
		}
	}

	private static String read(Path file) {
		try {
			return Files.readString(file);
		} catch (IOException e) {
			throw new AssertionError(e);
		}
	}

	private static String quote(Path p) {
		return '"' + p.toString().replace("\\", "\\\\") + '"';
	}
}
