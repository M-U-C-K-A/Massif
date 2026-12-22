# Writing WorldPainter layer files

`MakeLayers.java` writes one `.layer` file of each kind of custom layer with
WorldPainter's own classes, as its Export does, for the tests of
`crates/massif-legacy/tests/data/layers`. It is in WorldPainter's package
`org.pepsoft.worldpainter.layers.plants` to set a plant's settings.

With a WorldPainter checkout built (`WPCore/target/WPCore-*.jar`) and
Java 17 or later:

```sh
cd WorldPainter/WPCore && mvn -o -q dependency:build-classpath -Dmdep.outputFile=/tmp/wpcore.cp
CP="$(cat /tmp/wpcore.cp):$PWD/target/WPCore-2.27.2-modernised.14.jar"
javac -proc:none -cp "$CP" -d /tmp/wp-layers MakeLayers.java
java -Djava.awt.headless=true -cp "/tmp/wp-layers:$CP" org.pepsoft.worldpainter.layers.plants.MakeLayers <folder>
```

## Comparing exports with WorldPainter's

`CutWorld.java` cuts a few tiles out of a large `.world`, `ExportWorld.java`
exports a `.world` with WorldPainter itself, and `MakeParityWorld.java` writes
the small map of `crates/massif-anvil/tests/data/parity`. The test
`crates/massif-anvil/tests/wp_parity.rs` compares Massif's export with
WorldPainter's: of that map at every run, and of a piece of a real one when
asked. `MakeGapsWorld.java` writes a second small map (custom terrains of
blobs, rivers, a stream down a slope, fallen leaves), and `WriteColumns.java`
the blocks of its WorldPainter export (`gaps-columns.txt.gz`). They are
compiled as `MakeLayers.java`, with `stubs/` for worlds that
use the Slabify plugin (its layer is read, and nothing laid where it is
painted). `CutWorld` needs `--add-opens java.base/java.io=ALL-UNNAMED`.
