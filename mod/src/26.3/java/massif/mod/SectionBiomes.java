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
import net.minecraft.core.QuartPos;
import net.minecraft.core.Registry;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.PalettedContainerRO;

/** The biomes of a chunk, as Minecraft 26.3 holds them; the other versions have their own in {@code src/<version>}. */
final class SectionBiomes {
	/** Gives whole sections of a chunk their biomes; the others keep theirs. */
	static void fill(Registry<Biome> registry, Map<Integer, PalettedContainerRO<Holder<Biome>>> sections, LevelChunk chunk) {
		chunk.fillBiomesFromNoise((x, y, z) -> at(registry, sections, chunk, x, y, z));
	}

	/** The biome to put at a cell (in quarter blocks) of a chunk: the one given for its section, else the one there. */
	private static Holder<Biome> at(Registry<Biome> registry, Map<Integer, PalettedContainerRO<Holder<Biome>>> sections, LevelChunk chunk, int x, int y, int z) {
		// Asked by cells of 4 blocks.
		PalettedContainerRO<Holder<Biome>> to = sections.get(QuartPos.toSection(y));
		return to != null ? registry.getOrThrow(to.get(x & 3, y & 3, z & 3).unwrapKey().orElseThrow()) : chunk.getNoiseBiome(x, y, z);
	}

	/** A section's biomes as Massif sends them, one per cell of 4 blocks, as the game holds them. */
	static Optional<PalettedContainerRO<Holder<Biome>>> sent(PalettedContainerFactory factory, Tag tag) {
		return factory.biomeContainerCodec().parse(NbtOps.INSTANCE, tag).result().map(section -> section);
	}
}
