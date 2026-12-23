# Live in Minecraft (beta)

Massif's mod for Minecraft links the world you play with Massif: press **G** in the game, Massif opens on the land around you, and what you change there comes into the world as you make it. Sculpt, paint terrains and biomes, build villages and paths, dig caves, place structures: the world takes it once the stroke is done, without exporting anything yourself.

It works in **a world you play alone**, on the computer Massif runs on, with Minecraft Java **26.3** or **26.4** and Fabric. It is a beta: keep a copy of a world you care about.

The link is the work of **Archietect**, from his fork of Massif (Prometheus-Laboratories/Matlas).

## Setting it up

1. Put the mod of your version, and Fabric API, in the game's `mods` folder ([how to build it](../mod/README.md)).
2. Open a world and press **G** (Options ▸ Controls ▸ Key Binds ▸ Massif to change it).
3. The first time, tell the game where Massif is: the **▼** button beside **Launch Massif**, then type the path or **Browse…**, and **Save**.

Massif opens in its own window on the 33 × 33 chunks around you (528 × 528 blocks), read as **File ▸ Import Minecraft World…** reads them, with what stands on the ground and the underground kept block for block. Keep both windows side by side: the game goes on while you work in Massif.

## What G shows

- **Mode: Live**: each change made in Massif is written into the world at once, and outlined in your colour for a few seconds.
- **Mode: Preview**: the changes are shown to you, outlined, and the world keeps its blocks. **Apply** writes them, **Discard** shows the world as it is. Going back to Live applies them.
- **Undo** and **Redo** step Massif's own history, as Ctrl+Z and Ctrl+Y in Massif do, and the world follows: what was there comes back, with what a chest or a sign held. With Massif closed, they take back or write again your last changes from the world's own log; a block comes back only where the world still holds what the change wrote.
- **New area here**: Massif moves to the land around where you stand now. When everything in the map open was sent to the game, it is replaced without asking.
- **Whole world**: every chunk the dimension has saved, the nearest first, up to 16,384 chunks (a square of 2,048 blocks a side). Pressed again, only the chunks new or changed since come.
- **World sync** (off at first): what changes in the world, blocks placed or broken and explosions, comes into Massif's map too. It is not a step to undo: Undo takes back your own changes. The world changing by itself (water flowing, plants growing) is not sent.
- **Teleport**: right-click Massif's 2D map with the Pan tool, then **Teleport here in the game**.

While linked, the game shows a ball where Massif looks from, with an arrow to the block under its pointer; Massif shows you in its 3D views and on its maps, with your skin and your pose.

**Settings ▸ Minecraft Sync** in Massif sets the pace: the **update interval**, how many chunks the game sends back at most every 5 seconds (the others wait, none is lost), and how long Massif looks for a game that no longer answers.

## What comes into the world

Only what Massif changed. Massif exports the tiles it changed and those their objects reach, twice: as the map was and as it is; the game compares them block by block and writes only the blocks that differ. What an import and an export round off never reaches the world, and the blocks you placed meanwhile stay, unless Massif changes the same block. Undoing that change in Massif brings back the block the world held, yours included.

- **Blocks** are written as they are: no water starts to flow, no sand falls.
- **Chests, signs and other blocks that hold something** come with what Massif gives them: a text, a chest's loot.
- **Biomes** come with the blocks. In Preview they show only after Apply.
- **Water** beside a change is not settled as an export settles it. Export the map for that.
- **Villagers and other creatures** of a structure do not come. Export the map for them.
- **Height**: when the map is made taller than the world, the screen offers **Rejoin to take Massif's height**. Only then is Massif's data pack put into the world, which is saved and opened again. A map made lower leaves the world its height.

Looking around, the flight's speed, the Render side's settings, colours and names change nothing of the land: nothing is sent for them.

## What is let in and out

- Nothing leaves the computer. The game and Massif share a folder, `massif-link` in the game's folder. Your pose goes from the game to Massif over a connection of this computer only, to who says a token first: it is new each time the game starts, and written where only your account reads it.
- The mod does nothing on a server, nor in another player's world opened to LAN; a guest in yours cannot use it.
- Massif opens only the land the game wrote beside its request. The game reads only the sends of that folder, writes only in the chunks it sent and within the world's height, and leaves out what it does not know. What either reads from a file or the connection is bounded.
- What each change replaced is kept in the world's folder (`massif/`), the last 1,000 changes, to be undone.

## How it works

**G** asks the world for the chunks around the player, 32 at a time, without their light. The game writes them as the region files of a world of their own, `world-<seq>`, with a `level.dat`, then writes `request.massiflink` (that world, the dimension, the chunks, the game's version) and opens Massif on it. A Massif linked already sees the file change.

Each time the map rests after a change, Massif finds the tiles whose land differs from what it sent last, exports them to `sent-<seq>-<n>`, and those the game meets for the first time as they were imported to `base-<seq>-<n>`. `sent.json` names them:

| Field | Holds |
|---|---|
| `seq`, `n` | the request, and the send's number |
| `sent`, `base` | the two folders; `base` is null when nothing is met for the first time |
| `chunks` | the boxes of chunks to compare, `[x0, z0, x1, z1]`; null for all of the land |
| `rebased` | the chunks taken in from the world since the last send, compared with `base` again |

The game takes the sends in turn, compares, and gives the blocks that differ to the world's side, in parts of 500,000, which checks each against the land it sent and the world's height, loads the chunks in the background and writes them, the world ticking in between.

The other files of the folder: `progress.json` and `cancel.json` (the land coming in), `history.json` (the game's Undo and Redo), `view.json` (where Massif looks, and its pace), `teleport.json`, `players.port` (the connection's port, then its token) and `skins/`.

The code: `crates/massif-app/src/game_link.rs`, `game_sync.rs`, `game_players.rs`, and `mod/src/main/java/massif/mod/`. The test `what_is_made_goes_to_the_game_and_undone_comes_back` plays the loop on Massif's side; `.github/workflows/mod.yml` plays it in the real game, Massif's command line at the other end.
