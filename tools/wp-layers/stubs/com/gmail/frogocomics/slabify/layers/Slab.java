package com.gmail.frogocomics.slabify.layers;

import com.gmail.frogocomics.slabify.shape.Shape;
import org.pepsoft.worldpainter.layers.CustomLayer;

import java.util.Map;

/**
 * A stand-in for the layer of the Slabify plugin, with its fields only, so
 * that a world that uses it can be read without the plugin. It has no
 * exporter: nothing is laid where it is painted.
 */
public class Slab extends CustomLayer {
    private Slab() {
        super("Slab", "", DataSize.BIT, 0, null);
    }

    boolean conquest, mimic, replace, stacking;
    float height;
    Interpolation interpolation;
    Map<String, Object> mapping;
    Object material;
    Map<String, Shape.Options> shapes;

    public enum Interpolation { BILINEAR, BICUBIC, NEAREST, NEAREST_NEIGHBOR, NONE }

    private static final long serialVersionUID = 2L;
}
