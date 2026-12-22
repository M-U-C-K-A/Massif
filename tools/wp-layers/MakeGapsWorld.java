package org.pepsoft.worldpainter.layers.plants;

import org.pepsoft.minecraft.Material;
import org.pepsoft.worldpainter.*;
import org.pepsoft.worldpainter.layers.groundcover.GroundCoverLayer;
import org.pepsoft.worldpainter.layers.groundcover.GroundCoverLayer.EdgeShape;

import java.awt.Color;
import java.io.*;
import java.util.*;

import static org.pepsoft.worldpainter.Dimension.Anchor.NORMAL_DETAIL;

/**
 * Writes a WorldPainter world of one tile that holds what else maps made for
 * Conquest Reforged lay, in bands from north to south: custom terrains mixed
 * as blobs, on a slope; rivers laid as a cover that grows shallower towards
 * its banks, on level ground; a stream laid as a cover of water blocks, down
 * a slope; fallen leaves in smooth covers, whose blocks have no
 * <code>layers</code>:
 *
 *   MakeGapsWorld <out.world>
 *
 * For `massif-anvil/tests/wp_parity.rs`.
 */
public class MakeGapsWorld {
    static Material m(String name, Object... properties) {
        return Material.get(name, properties);
    }

    static MixedMaterial blobs(String name, float scale, Object... rows) {
        MixedMaterial.Row[] r = new MixedMaterial.Row[rows.length / 3];
        for (int i = 0; i < r.length; i++) {
            r[i] = new MixedMaterial.Row((Material) rows[3 * i], (Integer) rows[3 * i + 1], (Float) rows[3 * i + 2]);
        }
        return new MixedMaterial(name, r, -1, null, scale);
    }

    static GroundCoverLayer cover(int index, MixedMaterial material, int thickness, boolean smooth) {
        GroundCoverLayer layer = new GroundCoverLayer(material.getName(), material, new Color(60, 90, 200));
        layer.setThickness(thickness);
        layer.setSmooth(smooth);
        layer.setExportIndex(index);
        return layer;
    }

    static GroundCoverLayer cover(int index, String name, Material material, int thickness, boolean smooth) {
        return cover(index, new MixedMaterial(name, new MixedMaterial.Row(material, 1000, 1.0f), -1, null), thickness, smooth);
    }

    static GroundCoverLayer river(int index, String name, int depth, int width) {
        GroundCoverLayer layer = cover(index, name, Material.WATER, -depth, false);
        layer.setEdgeShape(EdgeShape.LINEAR);
        layer.setEdgeWidth(width);
        return layer;
    }

    public static void main(String[] args) throws Exception {
        Class.forName("org.pepsoft.worldpainter.DefaultPlugin");
        Configuration.setInstance(new Configuration());
        org.pepsoft.worldpainter.plugins.WPPluginManager.initialise(UUID.randomUUID(), WPContext.INSTANCE);
        long seed = 4242;
        TileFactory factory = TileFactoryFactory.createNoiseTileFactory(seed, Terrain.GRASS, -64, 320, 72, 30, false, true, 6f, 1.0);
        World2 world = new World2(DefaultPlugin.JAVA_ANVIL_1_20_5, seed, factory);
        world.setName("Gaps");
        MixedMaterial[] custom = {
            blobs("Even blobs", 1.0f, m("minecraft:stone"), 3, 1.0f, m("minecraft:granite"), 3, 1.0f, m("minecraft:andesite"), 3, 1.0f, m("minecraft:tuff"), 3, 1.0f),
            blobs("Uneven blobs", 1.5f, m("minecraft:andesite"), 6, 1.0f, m("minecraft:diorite"), 3, 2.0f, m("minecraft:calcite"), 1, 0.5f),
        };
        for (int i = 0; i < custom.length; i++) {
            Terrain.setCustomMaterial(i, custom[i]);
            world.setMixedMaterial(i, custom[i]);
        }
        Dimension dim = world.getDimension(NORMAL_DETAIL);
        dim.addTile(factory.createTile(0, 0));
        Tile tile = dim.getTileForEditing(0, 0);

        GroundCoverLayer leaves = cover(0, blobs("Undergrowth", 1.0f, m("conquest:lush_grass", "layers", "8"), 3, 1.0f, m("conquest:fallen_willow_leaves", "distance", "7", "offset_toggle", "true", "persistent", "true"), 2, 1.0f), 2, true);
        GroundCoverLayer fallen = cover(1, "Fallen leaves", m("conquest:fallen_willow_leaves", "distance", "7", "offset_toggle", "true", "persistent", "true"), 1, true);
        GroundCoverLayer layers = cover(2, "Grass layers", m("conquest:grass_block_layer", "layers", "8"), 1, true);
        GroundCoverLayer deep = river(3, "River", 3, 5), narrow = river(4, "Brook", 4, 5), stream = cover(5, "Stream", Material.WATER, 1, false);
        for (int y = 0; y < 128; y++) {
            for (int x = 0; x < 128; x++) {
                boolean level = y >= 48 && y < 84;
                tile.setHeight(x, y, level ? 70.3f : (float) (70 + 3 * Math.sin(x / 9.0) + 2 * Math.cos(y / 7.0 + x / 31.0)));
                tile.setWaterLevel(x, y, 30);
                tile.setTerrain(x, y, y >= 48 ? Terrain.STONE : x < 64 ? Terrain.getCustomTerrain(0) : Terrain.getCustomTerrain(1));
                // A river of any width: a disc, and an arm to the west.
                if (Math.hypot(x - 32, y - 66) < 14 || x < 32 && Math.abs(y - 66) < 4) {
                    tile.setBitLayerValue(deep, x, y, true);
                }
                if (Math.hypot(x - 96, y - 66) < 12 || x >= 96 && x < 124 && Math.abs(y - 60) < 2) {
                    tile.setBitLayerValue(narrow, x, y, true);
                }
                if (y >= 88 && y < 100 && x >= 4 && x < 124) {
                    tile.setBitLayerValue(stream, x, y, true);
                }
                if (y >= 104) {
                    tile.setBitLayerValue(x < 64 ? fallen : leaves, x, y, true);
                    if (x >= 64) {
                        tile.setBitLayerValue(layers, x, y, true);
                    }
                }
            }
        }
        new WorldIO(world).save(new FileOutputStream(args[0]));
    }
}
