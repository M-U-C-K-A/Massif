package org.pepsoft.worldpainter.layers.plants;

import org.pepsoft.minecraft.Material;
import org.pepsoft.worldpainter.*;
import org.pepsoft.worldpainter.layers.groundcover.GroundCoverLayer;

import java.awt.Color;
import java.io.*;
import java.util.*;

import static org.pepsoft.worldpainter.Dimension.Anchor.NORMAL_DETAIL;

/**
 * Writes a WorldPainter world of one tile that holds what maps made for
 * Conquest Reforged lay on a slope: smooth ground covers of layers (bands of
 * 16 blocks from north to south) under smooth covers of plants two blocks
 * thick (bands from west to east), the last band under water:
 *
 *   MakeParityWorld <out.world>
 *
 * For `massif-anvil/tests/wp_parity.rs`.
 */
public class MakeParityWorld {
    static Material m(String name, Object... properties) {
        return Material.get(name, properties);
    }

    static MixedMaterial blobs(String name, Object... rows) {
        MixedMaterial.Row[] r = new MixedMaterial.Row[rows.length / 2];
        for (int i = 0; i < r.length; i++) {
            r[i] = new MixedMaterial.Row((Material) rows[2 * i], (Integer) rows[2 * i + 1], 1.0f);
        }
        return new MixedMaterial(name, r, -1, null, 1.0f);
    }

    static GroundCoverLayer cover(int index, MixedMaterial material, int thickness) {
        GroundCoverLayer layer = new GroundCoverLayer(material.getName(), material, new Color(90, 140, 60));
        layer.setThickness(thickness);
        layer.setSmooth(true);
        layer.setExportIndex(index);
        return layer;
    }

    static GroundCoverLayer cover(int index, String name, Material material, int thickness) {
        return cover(index, new MixedMaterial(name, new MixedMaterial.Row(material, 1000, 1.0f), -1, null), thickness);
    }

    public static void main(String[] args) throws Exception {
        Class.forName("org.pepsoft.worldpainter.DefaultPlugin");
        Configuration.setInstance(new Configuration());
        org.pepsoft.worldpainter.plugins.WPPluginManager.initialise(UUID.randomUUID(), WPContext.INSTANCE);
        long seed = 4242;
        TileFactory factory = TileFactoryFactory.createNoiseTileFactory(seed, Terrain.GRASS, -64, 320, 72, 62, false, true, 6f, 1.0);
        World2 world = new World2(DefaultPlugin.JAVA_ANVIL_1_20_5, seed, factory);
        world.setName("Parity");
        Dimension dim = world.getDimension(NORMAL_DETAIL);
        dim.addTile(factory.createTile(0, 0));
        Tile tile = dim.getTileForEditing(0, 0);

        // Plants first, as such maps export them: the ground after takes
        // the lowest block of theirs.
        GroundCoverLayer[] plants = {
            null,
            cover(0, "Grass plants", m("conquest:grass", "layers", "8"), 2),
            cover(1, blobs("Fescue", m("conquest:meadow_fescue", "layers", "8", "height", "1"), 3, m("conquest:meadow_fescue", "layers", "8", "height", "2"), 2, m("conquest:sedge", "layers", "8"), 1), 2),
            cover(2, blobs("Undergrowth", Material.AIR, 4, m("conquest:lush_grass", "layers", "8"), 2, m("conquest:dead_cypress_leaves_slab", "layers", "8"), 2, m("conquest:wild_shrub", "layers", "8"), 3), 2),
            cover(3, "Offset fescue", m("conquest:meadow_fescue", "layers", "8", "offset_toggle", "true"), 3),
        };
        GroundCoverLayer[] ground = {
            null,
            cover(10, "Grass layers", m("conquest:grass_block_layer", "layers", "8"), 1),
            cover(11, "Soil slabs", m("conquest:rocky_sandy_soil_slab", "layers", "8"), 1),
            cover(12, blobs("Forest floor", m("conquest:fir_forest_floor_layer", "layers", "8"), 5, m("conquest:loamy_dirt_slab", "layers", "8"), 3, m("conquest:wet_purple_sand_layer", "layers", "8"), 2), 1),
            cover(13, "Thick sand", m("conquest:brown_sand_layer", "layers", "8"), 2),
            cover(14, "Snow", Material.SNOW_EIGHT_LAYERS, 1),
            null,
            cover(15, "Mud", m("conquest:thick_mud_slab", "layers", "8", "waterlogged", "true"), 1),
        };
        for (int y = 0; y < 128; y++) {
            for (int x = 0; x < 128; x++) {
                boolean sunk = y >= 112;
                tile.setHeight(x, y, (float) ((sunk ? 56 : 70) + 3 * Math.sin(x / 9.0) + 2 * Math.cos(y / 7.0 + x / 31.0)));
                tile.setWaterLevel(x, y, 62);
                tile.setTerrain(x, y, Terrain.GRASS);
                // Undergrowth over fescue in the sixth band: where the first
                // is bare the second shows.
                int px = x / 16;
                if (px == 5) {
                    tile.setBitLayerValue(plants[2], x, y, true);
                    tile.setBitLayerValue(plants[3], x, y, true);
                } else if (px < plants.length && plants[px] != null) {
                    tile.setBitLayerValue(plants[px], x, y, true);
                }
                GroundCoverLayer g = ground[y / 16];
                if (g != null) {
                    tile.setBitLayerValue(g, x, y, true);
                }
                // Two covers of ground, the thinner after the thicker.
                if (y / 16 == 6) {
                    tile.setBitLayerValue(ground[1], x, y, true);
                    tile.setBitLayerValue(ground[2], x, y, true);
                }
            }
        }
        new WorldIO(world).save(new FileOutputStream(args[0]));
    }
}
