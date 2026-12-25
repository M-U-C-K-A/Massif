**Undo and redo redraw only what changed**

Undoing or redoing a brush stroke draws again only the tiles the stroke touched, on the map and in the 3D views, as painting it did. The whole map was drawn again each time, which took over twenty seconds on the largest maps. Steps that may show anywhere (layers, caves, structures, a map resized) still draw everything again.
