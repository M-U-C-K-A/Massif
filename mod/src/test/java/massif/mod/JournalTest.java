/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.UUID;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class JournalTest {
	private static final UUID ALEX = UUID.fromString("00000000-0000-0000-0000-00000000000a"), STEVE = UUID.fromString("00000000-0000-0000-0000-00000000000b");

	private static Journal.Entry change(Journal j, UUID player) {
		Journal.Entry e = new Journal.Entry();
		e.id = j.next++;
		e.player = player;
		e.name = player == ALEX ? "Alex" : "Steve";
		e.dimension = "minecraft:overworld";
		e.time = 1_700_000_000_000L + e.id;
		j.log.add(e);
		return e;
	}

	@Test
	void a_players_undo_and_redo_follow_their_own_changes(@TempDir Path dir) {
		Journal j = Journal.load(dir);
		for (int i = 1; i <= 5; i++) change(j, i % 2 == 1 ? ALEX : STEVE);
		assertEquals(5, j.last(ALEX, false).id);
		assertNull(j.last(ALEX, true));
		// Alex undoes 5 then 3: 3 is redone first, then 5.
		j.log.get(5 - 1).undone = true;
		j.log.get(3 - 1).undone = true;
		assertEquals(1, j.last(ALEX, false).id);
		assertEquals(3, j.last(ALEX, true).id);
		assertArrayEquals(new int[] {1, 2}, j.undos(ALEX));
		assertArrayEquals(new int[] {2, 0}, j.undos(STEVE));
		// A new change: what was undone before it is no longer redone.
		change(j, ALEX);
		assertNull(j.last(ALEX, true));
		assertArrayEquals(new int[] {2, 0}, j.undos(ALEX));
		// One of Steve's in the middle undone: his Undo still takes his last.
		j.log.get(2 - 1).undone = true;
		assertEquals(4, j.last(STEVE, false).id);
		assertNull(j.last(STEVE, true));
	}

	@Test
	void the_colour_and_the_log_are_saved_and_read_back(@TempDir Path dir) {
		Journal j = Journal.load(dir);
		assertEquals(Journal.COLOR, j.color);
		j.color = 0x123456;
		change(j, ALEX).undone = true;
		j.save();
		Journal.flush();

		Journal k = Journal.load(dir);
		assertEquals(0x123456, k.color);
		assertEquals(ALEX, k.log.getFirst().player);
		assertTrue(k.log.getFirst().undone);
		assertEquals(2, k.next);
	}

	@Test
	void a_log_with_entries_that_make_no_sense_is_read_without_them(@TempDir Path dir) throws Exception {
		Files.writeString(dir.resolve("journal.json"), "{\"log\": [null, {\"id\": 1}, {\"id\": 2, \"player\": \"" + ALEX + "\", \"dimension\": \"Not A Name\"}], \"next\": 3}");
		assertTrue(Journal.load(dir).log.isEmpty());
		Files.writeString(dir.resolve("journal.json"), "{\"log\": null}");
		assertTrue(Journal.load(dir).log.isEmpty());
	}

	@Test
	void an_unreadable_journal_is_set_aside_not_written_over(@TempDir Path dir) throws Exception {
		Files.writeString(dir.resolve("journal.json"), "{\"log\": [");
		Journal j = Journal.load(dir);
		assertTrue(j.log.isEmpty());
		assertEquals("{\"log\": [", Files.readString(dir.resolve("journal.unreadable.json")));
	}
}
