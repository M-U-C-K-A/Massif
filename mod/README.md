# Massif for Minecraft (beta)

The mod links the Minecraft world you play to [Massif](../README.md), the map editor. Press **G** in the game: Massif opens on the land around you, and what you change there (relief, terrains, biomes, structures, paths, villages, caves, water) comes into the world as you make it. Nothing to export.

**Minecraft Java 26.3 and 26.4**, with **Fabric** and Fabric API, in **a world you play alone**, on the computer Massif runs on. It does nothing on a server, nor in another player's world opened to LAN.

It is a beta: keep a copy of a world you care about.

*This mod is the work of [Archietect](https://github.com/Prometheus-Laboratories/Matlas), from his fork of Massif. This is its part for a world played alone, brought into Massif and hardened. GPL-3.0-or-later, as Massif.*

## Features

- **Live**: each change made in Massif is written into the world, outlined in your colour.
- **Preview**: you see the changes, the world does not hold them, until you **Apply** or **Discard** them.
- **Undo / Redo**: the game and Massif share one history. With Massif closed, the world's own log takes your last changes back.
- **New area here / Whole world**: the 33 × 33 chunks around you, or up to 16,384 saved chunks.
- **World sync**: what changes in the game (blocks placed or broken, explosions) comes into Massif.
- **Players and camera**: you show in Massif with your skin; in the game, an eye shows where Massif looks.
- **Teleport**: right-click Massif's 2D map ▸ *Teleport here in the game*.

Only what Massif changed is written: blocks you placed stay, unless Massif changes the same block. A chest whose place Massif takes has its items back when you undo.

## Install

The mod is built with a JDK 25:

```bash
cd mod
./gradlew build      # Windows: .\gradlew.bat build
```

The jars are in `mod/versions/<version>-fabric/build/libs`. Put the one of your version, and Fabric API, in your `mods` folder.

## First use

1. Open a world and press **G**.
2. The first time, click **▼** beside **Launch Massif**, give the path to Massif, then **Save**. The `MASSIF_EXE` environment variable does the same.
3. Choose **New area here**. Massif opens: keep both windows side by side.
4. Sculpt or paint in Massif and the world follows. **G** or **Back to game** closes the screen; the link stays.

When in doubt, switch to **Mode: Preview** before drawing.

## Keys and commands

**G** opens the screen; the keys that import the area or the whole world are yours to set (Options ▸ Controls ▸ Key Binds ▸ Massif).

| Command | Does |
|---|---|
| `/massif` | opens the screen |
| `/massif mode live` · `preview` | live or preview |
| `/massif apply` · `discard` | applies or discards the preview |
| `/massif undo` · `redo` | takes a change back, or makes it again |
| `/massif area` · `whole` | imports the land around you, or the whole world |
| `/massif sync on\|off` | World sync |
| `/massif launch` | opens Massif |
| `/massif rejoin` | rejoins the world to take Massif's height |
| `/massif color 4fa3ff` | your colour |
| `/massif option open on\|off` | open Massif with the screen |
| `/massif option import on\|off` | import at each opening |
| `/massif path <path>` | where Massif is |

## What it does not do yet

- Villagers and other creatures of a structure do not come: export the map for them.
- In Preview, biomes show only after **Apply**.
- Water beside a change is not settled as an export settles it.
- Servers and several people on one map: not in this version.

How it works, and what it lets in and out: [Live in Minecraft](../docs/minecraft-link.md).

## Tests

`./gradlew :26.3-fabric:runClientGameTest` plays the whole loop in a real client (it opens the game's window). With `MASSIF_CLI` (Massif's command line) and `MASSIF_JAR` (the game's jar), Massif itself imports the land and sends it back. GitHub runs it for each branch that touches the mod (`.github/workflows/mod.yml`).
