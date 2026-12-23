/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonParser;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Set;
import java.util.stream.LongStream;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.phys.AABB;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class LinkTest {
	@Test
	void a_request_replaces_the_last_one_and_a_send_is_read(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		Files.createDirectories(dir.resolve("base-1/region"));
		Files.createDirectories(dir.resolve("sent-1-2"));
		Files.createDirectories(dir.resolve("world-1/region"));
		Files.createDirectories(dir.resolve("world-7/region"));
		Files.writeString(dir.resolve("sent.json"), "{}");
		link.write(new Link.Request(7, "C:/saves/New World", "overworld", new int[] {-16, -16, 16, 16}, "26.3"));
		// The folders of the request before are gone, and so is what Massif told of it; the land of this one stays.
		assertFalse(Files.exists(dir.resolve("base-1")));
		assertFalse(Files.exists(dir.resolve("sent-1-2")));
		assertFalse(Files.exists(dir.resolve("world-1")));
		assertTrue(Files.exists(dir.resolve("world-7/region")));
		assertNull(link.sent());
		var request = JsonParser.parseString(Files.readString(link.requestFile())).getAsJsonObject();
		assertEquals(7, request.get("seq").getAsLong());
		assertEquals("[-16,-16,16,16]", request.get("area").toString());
		// As Massif writes it (game_link.rs).
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\": 3, \"base\": \"C:\\\\link\\\\base-7\", \"sent\": \"C:\\\\link\\\\sent-7-3\"}");
		Link.Sent sent = link.sent();
		assertEquals(3, sent.n());
		assertEquals(dir.resolve("sent-7-3"), sent.sent());
		assertEquals(dir.resolve("base-7"), sent.base());
		assertNull(sent.chunks());
		// A send of what changed, nothing met for the first time; one passed over, read from its own folder.
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\": 5, \"base\": null, \"sent\": \"C:\\\\link\\\\sent-7-5\", \"chunks\": [[-1, -1, 8, 8]]}");
		assertNull(link.sent().base());
		assertEquals("[-1, -1, 8, 8]", java.util.Arrays.toString(link.sent().chunks()[0]));
		Files.createDirectories(dir.resolve("sent-7-4"));
		Files.writeString(dir.resolve("sent-7-4/send.json"), "{\"seq\": 7, \"n\": 4, \"base\": \"C:\\\\link\\\\base-7-4\", \"sent\": \"C:\\\\link\\\\sent-7-4\", \"chunks\": null}");
		assertEquals(dir.resolve("base-7-4"), link.sent(7, 4).base());
		assertNull(link.sent(7, 3));
		Files.writeString(dir.resolve("sent.json"), "{\"seq\": 7, \"n\"");
		assertNull(link.sent());
	}

	@Test
	void where_massif_looks_is_read_until_it_goes_quiet(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		assertNull(link.view());
		// As Massif writes it (game_link.rs): a 3D view's camera has no area.
		Path file = dir.resolve("view.json");
		Files.writeString(file, "{\"eye\":[-800.5,300.0,-400.5],\"target\":[-790.5,70.0,-380.5],\"area\":[-1000.0,-600.0,-600.0,-200.0]}");
		Link.View view = link.view();
		assertEquals(300.0, view.eye()[1]);
		assertEquals(-200.0, view.area()[3]);
		Files.writeString(file, "{\"eye\":[1.0,2.0,3.0],\"target\":[4.0,5.0,6.0],\"area\":null}");
		Files.setLastModifiedTime(file, java.nio.file.attribute.FileTime.fromMillis(System.currentTimeMillis() + 1000));
		assertNull(link.view().area());
		// Not said again for a while: Massif is gone.
		Files.setLastModifiedTime(file, java.nio.file.attribute.FileTime.fromMillis(System.currentTimeMillis() - Link.VIEW_ALIVE - 1000));
		assertNull(link.view());
	}

	@Test
	void a_send_names_only_the_links_own_folders(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		Path file = dir.resolve("sent.json");
		for (String sent : List.of("/home/alex/saves/World", "sent-8-1", "sent-7-2", "sent-7-1/..", "..")) {
			Files.writeString(file, "{\"seq\": 7, \"n\": 1, \"base\": null, \"sent\": \"" + sent + "\"}");
			assertNull(link.sent(), sent);
		}
		Files.writeString(file, "{\"seq\": 7, \"n\": 1, \"base\": \"world-7\", \"sent\": \"sent-7-1\"}");
		assertNull(link.sent());
		// One elsewhere under the same name is read in the link's folder.
		Files.writeString(file, "{\"seq\": 7, \"n\": 1, \"base\": null, \"sent\": \"/elsewhere/sent-7-1\"}");
		assertEquals(dir.resolve("sent-7-1"), link.sent().sent());
	}

	@Test
	void what_is_too_large_or_out_of_the_world_is_not_read(@TempDir Path dir) throws Exception {
		Link link = new Link(dir);
		Path view = dir.resolve("view.json");
		Files.writeString(view, "{\"eye\":[1e300,2.0,3.0],\"target\":[4.0,5.0,6.0],\"area\":null}");
		assertNull(link.view());
		Files.writeString(view, "{\"eye\":[1.0,2.0,3.0],\"target\":[4.0,5.0,6.0],\"area\":[1.0]}");
		Files.setLastModifiedTime(view, java.nio.file.attribute.FileTime.fromMillis(System.currentTimeMillis() + 1000));
		assertNull(link.view());
		Files.writeString(dir.resolve("teleport.json"), "{\"x\": 1, \"z\": 2, \"more\": \"" + "a".repeat(1 << 17) + "\"}");
		assertNull(link.teleport());
		Files.writeString(dir.resolve("teleport.json"), "{\"x\": 1, \"z\": 2}");
		assertEquals("[1, 2]", java.util.Arrays.toString(link.teleport()));
		assertFalse(Files.exists(dir.resolve("teleport.json")));
	}

	@Test
	void only_the_land_sent_is_compared() {
		Set<Long> land = Set.of(ChunkPos.pack(0, 0), ChunkPos.pack(1, 0), ChunkPos.pack(5000, 5000));
		assertEquals(land, Set.copyOf(Diff.chunks(land, null)));
		assertEquals(List.of(ChunkPos.pack(1, 0)), Diff.chunks(land, new int[][] {{1, -2, 3, 9}}));
		// Boxes as large as numbers go, turned over, short or missing.
		assertEquals(land, Set.copyOf(Diff.chunks(land, new int[][] {{Integer.MIN_VALUE, Integer.MIN_VALUE, Integer.MAX_VALUE, Integer.MAX_VALUE}})));
		assertTrue(Diff.chunks(land, new int[][] {{3, 3, 0, 0}, {1, 2}, null}).isEmpty());
	}

	@Test
	void a_height_pack_is_taken_only_as_the_game_would(@TempDir Path dir) throws Exception {
		Path pack = dir.resolve("export/datapacks/massif_build_limits"), type = pack.resolve(Bridge.Height.TYPE);
		assertNull(Bridge.Height.of(dir.resolve("export")));
		Files.createDirectories(type.getParent());
		Files.writeString(pack.resolve(Bridge.Height.META), "{\"pack\": {}}");
		Files.writeString(pack.resolve("more.txt"), "not Massif's");
		for (String limits : List.of("\"min_y\": -64, \"height\": 9000", "\"min_y\": -63, \"height\": 512", "\"min_y\": 0", "\"min_y\": 2000, \"height\": 512")) {
			Files.writeString(type, "{" + limits + "}");
			assertNull(Bridge.Height.of(dir.resolve("export")), limits);
		}
		Files.writeString(type, "{\"min_y\": -64, \"height\": 1024}");
		Bridge.Height h = Bridge.Height.of(dir.resolve("export"));
		assertEquals(1024, h.height());
		h.write(dir.resolve("world"));
		assertEquals(h, new Bridge.Height(Files.readString(dir.resolve("world/datapacks/massif_build_limits/pack.mcmeta")), Files.readString(dir.resolve("world/datapacks/massif_build_limits").resolve(Bridge.Height.TYPE)), -64, 1024));
		assertFalse(Files.exists(dir.resolve("world/datapacks/massif_build_limits/more.txt")));
	}

	@Test
	void the_players_are_told_to_who_says_the_token(@TempDir Path dir) throws Exception {
		String token = "0123456789abcdef";
		assertTrue(Players.said(said(token + "\nand more"), token));
		for (String no : List.of("", token, "\n", token + "0\n", "0123456789abcdeF\n")) assertFalse(Players.said(said(no), token), no);
		Path file = dir.resolve("players.port");
		Link.writePrivate(file, "1234\n" + token + "\n");
		if (file.getFileSystem().supportedFileAttributeViews().contains("posix")) assertEquals("rw-------", java.nio.file.attribute.PosixFilePermissions.toString(Files.getPosixFilePermissions(file)));
	}

	private static java.io.InputStream said(String line) {
		return new java.io.ByteArrayInputStream(line.getBytes(java.nio.charset.StandardCharsets.US_ASCII));
	}

	@Test
	void changes_are_boxed_by_column_then_by_chunk() {
		List<AABB> one = Bridge.boxes(WorldBridge.boxes(new long[] {BlockPos.asLong(5, 70, -3), BlockPos.asLong(5, 64, -3), BlockPos.asLong(5, 66, -3)}));
		assertEquals(List.of(new AABB(5, 64, -3, 6, 71, -2)), one);
		// More columns than are drawn one by one: a box a chunk.
		long[] many = LongStream.range(0, 80 * 80).map(i -> BlockPos.asLong((int) (i % 80), 60 + (int) (i % 3), (int) (i / 80) - 40)).toArray();
		List<AABB> chunks = Bridge.boxes(WorldBridge.boxes(many));
		assertEquals(6 * 5, chunks.size());
		assertTrue(chunks.contains(new AABB(0, 60, -48, 16, 63, -32)));
		assertEquals(64, chunks.stream().mapToDouble(b -> b.minX).max().orElseThrow());
		assertEquals(32, chunks.stream().mapToDouble(b -> b.minZ).max().orElseThrow());
	}
}
