# Working on one map at the same time

**File ▸ Work Together…** puts several people on one map at once, each in
their own Massif. One is the **host**: the map is theirs, and it goes from
their computer to the others' with no server in between. What one does, the
others see a moment later. Nothing is shared until you ask for it.

To send work back and forth in files instead, with a review, see
[Working on one map together](versioning.md).

## Sharing a map

1. Open the map, then **File ▸ Work Together… ▸ Share this map**.
2. Check **Your address**: how the others reach this computer (see below).
3. Copy a link and send it: **To change the map**, or **To look only**.

Whoever has a link can come in, up to 16 people. The window lists who is
there: make someone an **Editor** or a **Viewer**, or **Remove** them.
Removing someone, or making them a viewer, also makes new links, so that the
one they have opens nothing more; **New links** does it without removing
anyone. **Stop sharing**, opening another map or quitting Massif ends it.

## Joining a map

Paste the link in **File ▸ Work Together… ▸ Join a map**. Links are pasted
there: your system does not open them by itself. Massif says where the link
leads and as what you join, and connects only once you agree. If the map you
have open has changes not saved, you are asked about them before it is
replaced, and again if you went on working on it while the shared one came.

The shared map is a copy of your own: save it whenever you like. When the
host stops, or the connection is lost, it stays open as it is.

## How people reach each other

The others must be able to open a connection to the host's computer. Only
the host has something to set up.

- **On the same network** (the same home or office): nothing to do. The
  address Massif proposes is the host's on that network. The computer's
  firewall may ask whether Massif may receive connections: allow it.
- **From elsewhere, with a VPN** (Tailscale, ZeroTier, WireGuard…): everybody
  joins the same VPN, and the host puts their address on it in **Your
  address**. Nothing is opened to the internet.
- **From elsewhere, by port forwarding**: in the router's settings, forward
  the port (47150, TCP, unless you chose another) to the host's computer,
  and put the router's public address in **Your address**, followed by `:`
  and the port if the router's is another. Some providers give no public
  address of one's own; a VPN is then the way.

Massif listens on IPv4 only.

## What is shared

Everything the map holds: heights, water, terrains and layers, levels,
dimensions, caves, sculpted chunks, objects, areas and their graphs,
villages, buildings, walls, paths and rivers, the terrains and layers' definitions,
and the map's settings. Where the others point shows on the 2D map, with
their name. Your view, your selection and your tools stay yours, as do the
map's save points.

What cannot be shared is said, never left out in silence: a change too large
to be sent (64 MB) is put back, with a message. Two things do not travel:
**images** named by a terrain graph's nodes (put the file on each computer),
and files outside the map, whose paths are never sent.

The host's order decides. When two people change the same place at the same
moment, the host's Massif takes one after the other; a change that no longer
has a place (it moves a house someone has just removed) is put back, with a
message saying why.

**Undo** takes back your own last change, whatever the others did since, and
leaves theirs. What someone changed again after you stays as they left it.

Something that goes over the whole map (applying the terrain graph, a
populate) holds the others' changes back until it is done.

## What protects it

- Everything is encrypted, and what is changed on the way is found and
  refused: the Noise protocol (`Noise_NKpsk0_25519_ChaChaPoly_BLAKE2s`),
  with the `snow` crate. The link holds the host's key and a secret: Massif
  talks only to that host, and the host only to those who have a link. An
  address alone opens nothing. Send links as you would a password.
- What comes from the others is checked before it touches your map: its
  size, its positions, its numbers. A connection that sends what does not
  read is closed.
- Viewers write nothing: the host's Massif refuses it, whatever theirs does.
- The host learns the network address of whoever joins, and they learn the
  host's. Share with people you know.

Both sides need a Massif that speaks the same version of this protocol,
which can span several versions of the app; it says so otherwise.

This comes after Archietect's work in Prometheus-Laboratories/Matlas.
