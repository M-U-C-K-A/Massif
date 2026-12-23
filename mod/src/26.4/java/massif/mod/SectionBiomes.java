/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import java.util.Map;
import java.util.Optional;
import net.minecraft.core.Holder;
import net.minecraft.core.SectionPos;
import net.minecraft.core.Registry;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.PalettedContainerRO;

/** The biomes of a chunk, as Minecraft 26.4 holds them; the other versions have their own in {@code src/<version>}. */
final class SectionBiomes {
	/** Gives whole sections of a chunk their biomes; the others keep theirs. */
	static void fill(Registry<Biome> registry, Map<Integer, PalettedContainerRO<Holder<Biome>>> sections, LevelChunk chunk) {
		chunk.fillBiomes((x, y, z) -> at(registry, sections, chunk, x, y, z));
	}

	/** The biome to put at a cell (in quarter blocks) of a chunk: the one given for its section, else the one there. */
	private static Holder<Biome> at(Registry<Biome> registry, Map<Integer, PalettedContainerRO<Holder<Biome>>> sections, LevelChunk chunk, int x, int y, int z) {
		// Asked block by block.
		PalettedContainerRO<Holder<Biome>> to = sections.get(SectionPos.blockToSectionCoord(y));
		return to != null ? registry.getOrThrow(to.get(x & 15, y & 15, z & 15).unwrapKey().orElseThrow()) : chunk.getBiome(x, y, z);
	}

	/** A section's biomes as Massif sends them, one per cell of 4 blocks, as the game holds them. */
	static Optional<PalettedContainerRO<Holder<Biome>>> sent(PalettedContainerFactory factory, Tag tag) {
		return factory.noiseBiomeContainerCodec().parse(NbtOps.INSTANCE, tag).result().map(cells -> {
			var blocks = factory.createForBiomes();
			for (int y = 0; y < 16; y++) for (int z = 0; z < 16; z++) for (int x = 0; x < 16; x++) blocks.getAndSetUnchecked(x, y, z, cells.get(x >> 2, y >> 2, z >> 2));
			return blocks;
		});
	}
}
