/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.Arrays;
import java.util.Comparator;
import java.util.stream.Stream;

/**
 * The folder the game and Massif share ({@code massif-link} in the game's folder): the request the game writes
 * when G is pressed, and {@code sent.json}, which Massif writes each time it has exported a change of its map.
 * Both are written whole, moved into place, so neither side ever reads half a file.
 */
final class Link {
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

	/** The land around the player, asked of Massif. {@code area} is in chunks, {@code [x0, z0, x1, z1]} inclusive. */
	record Request(long seq, String world, String dimension, int[] area, String version) {}

	/**
	 * A change of Massif's map, exported to {@code sent}: {@code base} holds the land as imported of the chunks the game
	 * meets for the first time (null when there are none), and {@code chunks} the boxes of chunks to compare,
	 * {@code [x0, z0, x1, z1]} inclusive each (null: all of the area). {@code rebased}, {@code [x, z]} each: the chunks
	 * Massif took from the world since its last send, compared from then on with its land as taken in ({@code base}).
	 */
	record Sent(long seq, long n, Path base, Path sent, int[][] chunks, int[][] rebased) {}

	/**
	 * Where Massif looks, in blocks: its eye (above the middle of its 2D map, or a 3D view's camera), the point it
	 * looks at (the block under its pointer), and what its 2D map shows, {@code [x0, z0, x1, z1]}, or null.
	 */
	record View(double[] eye, double[] target, double[] area, int every, Integer limit, double[] center) {}

	/** The most a small file of the link weighs, in bytes, and the most boxes of chunks a send names. */
	private static final int SMALL = 64 << 10, MOST_BOXES = 65_536;
	/** Massif says where it looks at least every 2 s: older, it is gone. */
	static final long VIEW_ALIVE = 5000;

	final Path dir;
	private long viewTime;
	private View view;

	Link(Path dir) {
		this.dir = dir;
	}

	Path requestFile() {
		return dir.resolve("request.massiflink");
	}

	/** Writes the request, and removes the folders of the ones before: the land the server sent ({@code world-<seq>}), and Massif's exports of it. */
	void write(Request request) throws IOException {
		Files.createDirectories(dir);
		try (Stream<Path> old = Files.list(dir)) {
			for (Path p : old.filter(p -> p.getFileName().toString().matches("(base|sent|world)-\\d+(-\\d+)?") && !p.getFileName().toString().equals("world-" + request.seq())).toList()) delete(p);
		}
		Files.deleteIfExists(dir.resolve("sent.json"));
		writeWhole(requestFile(), GSON.toJson(request));
	}

	/** What Massif last told of, or null. */
	Sent sent() {
		return read(dir.resolve("sent.json"));
	}

	/** Send {@code n} of the request {@code seq}, as told in its own folder; null if it cannot be read. */
	Sent sent(long seq, long n) {
		return read(dir.resolve("sent-" + seq + "-" + n).resolve("send.json"));
	}

	private Sent read(Path file) {
		if (!Files.isRegularFile(file)) return null;
		try {
			JsonObject o = JsonParser.parseString(text(file, 4 << 20)).getAsJsonObject();
			JsonElement base = o.get("base"), chunks = o.get("chunks"), rebased = o.get("rebased");
			long seq = o.get("seq").getAsLong(), n = o.get("n").getAsLong();
			int[][] boxes = none(chunks) ? null : GSON.fromJson(chunks, int[][].class), again = none(rebased) ? new int[0][] : GSON.fromJson(rebased, int[][].class);
			if (boxes != null && boxes.length > MOST_BOXES) return null;
			return new Sent(seq, n, none(base) ? null : inside(base.getAsString(), "base-" + seq + "(-\\d+)?"), inside(o.get("sent").getAsString(), "sent-" + seq + "-" + n), boxes, again);
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	private static boolean none(JsonElement e) {
		return e == null || e.isJsonNull();
	}

	/**
	 * A folder Massif names, which can only be one of the link's own, as Massif names its sends: nothing else is read
	 * into the world, whatever the file says.
	 */
	private Path inside(String told, String name) throws IOException {
		String last = told.substring(Math.max(told.lastIndexOf('/'), told.lastIndexOf('\\')) + 1);
		if (!last.matches(name)) throw new IOException("not a folder of the link: " + last);
		return dir.resolve(last);
	}

	/** A file's text, refused past {@code most} bytes. */
	static String text(Path file, int most) throws IOException {
		try (InputStream in = Files.newInputStream(file)) {
			byte[] all = in.readNBytes(most + 1);
			if (all.length > most) throw new IOException(file.getFileName() + " is too large");
			return new String(all, StandardCharsets.UTF_8);
		}
	}

	/** The player's Undo and Redo, for Massif to step its map's history: {@code back} counts the undos less the redos asked for the request {@code seq}. */
	void history(long seq, long back) throws IOException {
		JsonObject o = new JsonObject();
		o.addProperty("seq", seq);
		o.addProperty("back", back);
		writeWhole(dir.resolve("history.json"), GSON.toJson(o));
	}

	/** Where Massif looks, read again only once Massif wrote it again; null once Massif has not said for a while. */
	View view() {
		try {
			long time = Files.getLastModifiedTime(dir.resolve("view.json")).toMillis();
			if (System.currentTimeMillis() - time > VIEW_ALIVE) return null;
			if (time != viewTime) {
				View v = GSON.fromJson(text(dir.resolve("view.json"), SMALL), View.class);
				view = v != null && v.eye() != null && v.target() != null && place(v.eye(), 3) && place(v.target(), 3) && (v.center() == null || place(v.center(), 3)) && (v.area() == null || place(v.area(), 4)) ? v : null;
				viewTime = time;
			}
			return view;
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	/** As many numbers as wanted, all within a world. */
	private static boolean place(double[] at, int n) {
		return at.length == n && Arrays.stream(at).allMatch(d -> Math.abs(d) <= 1e8);
	}

	/** Where Massif asked to send the player ({@code teleport.json}: x, z), taken once and removed; null if it did not. */
	int[] teleport() {
		Path file = dir.resolve("teleport.json");
		try {
			JsonObject o = JsonParser.parseString(text(file, SMALL)).getAsJsonObject();
			Files.delete(file);
			return new int[] {o.get("x").getAsInt(), o.get("z").getAsInt()};
		} catch (IOException | RuntimeException e) {
			return null;
		}
	}

	private long progressAt;

	/**
	 * How much of the land asked for is in ({@code progress.json}: seq, sent, total), for Massif to show, four times a
	 * second at most; removed once all is in. On the thread writing the land.
	 */
	void progress(long seq, int sent, int total, boolean done) throws IOException {
		Path file = dir.resolve("progress.json");
		if (done) {
			Files.deleteIfExists(file);
			return;
		}
		long now = System.currentTimeMillis();
		if (now - progressAt < 250) return;
		progressAt = now;
		JsonObject o = new JsonObject();
		o.addProperty("seq", seq);
		o.addProperty("sent", sent);
		o.addProperty("total", total);
		writeWhole(file, GSON.toJson(o));
	}

	/** Whether Massif cancelled the land {@code seq} coming in ({@code cancel.json}), taken once and removed with the progress. */
	boolean cancelled(long seq) {
		Path file = dir.resolve("cancel.json");
		if (!Files.exists(file)) return false;
		try {
			long asked = JsonParser.parseString(text(file, SMALL)).getAsJsonObject().get("seq").getAsLong();
			Files.delete(file);
			if (asked == seq) Files.deleteIfExists(dir.resolve("progress.json"));
			return asked == seq;
		} catch (IOException | RuntimeException e) {
			return false;
		}
	}

	/** Writes a file at once: a reader sees the old or the new, never a part. */
	static void writeWhole(Path file, String text) throws IOException {
		Path tmp = file.resolveSibling(file.getFileName() + ".tmp");
		Files.writeString(tmp, text);
		Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
	}

	/** As {@link #writeWhole}, a file only the player's own account may read, where the system's files have such rights (elsewhere the game's folder has them). */
	static void writePrivate(Path file, String text) throws IOException {
		Path tmp = file.resolveSibling(file.getFileName() + ".tmp");
		Files.deleteIfExists(tmp);
		if (file.getFileSystem().supportedFileAttributeViews().contains("posix")) Files.createFile(tmp, PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rw-------")));
		else Files.createFile(tmp);
		Files.writeString(tmp, text);
		Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
	}

	static void delete(Path p) throws IOException {
		if (!Files.exists(p)) return;
		try (Stream<Path> all = Files.walk(p)) {
			for (Path q : all.sorted(Comparator.reverseOrder()).toList()) Files.delete(q);
		}
	}

	/** Massif's executable: {@code MASSIF_EXE}, or the one chosen before ({@code config/massif.json}); null if neither. */
	static Path massif(Path config) {
		String env = System.getenv("MASSIF_EXE");
		if (env != null && !env.isBlank()) return Path.of(env);
		try {
			Path p = Path.of(config(config).get("massif").getAsString());
			return Files.isRegularFile(p) ? p : null;
		} catch (RuntimeException e) {
			return null;
		}
	}

	/** What {@code config/massif.json} holds; empty if there is none or it cannot be read. */
	private static JsonObject config(Path config) {
		try {
			return JsonParser.parseString(text(config.resolve("massif.json"), SMALL)).getAsJsonObject();
		} catch (IOException | RuntimeException e) {
			return new JsonObject();
		}
	}

	private static void save(Path config, JsonObject o) throws IOException {
		Files.createDirectories(config);
		writeWhole(config.resolve("massif.json"), GSON.toJson(o));
	}

	/** An On/Off option of {@code config/massif.json}, {@code unset} while never set. */
	static boolean option(Path config, String name, boolean unset) {
		try {
			return config(config).get(name).getAsBoolean();
		} catch (RuntimeException e) {
			return unset;
		}
	}

	static void setOption(Path config, String name, boolean on) throws IOException {
		JsonObject o = config(config);
		o.addProperty(name, on);
		save(config, o);
	}

	/** The system's own file picker (the game has none, and no AWT): Massif's executable picked, or null. Blocks. */
	static Path pickMassif() throws IOException, InterruptedException {
		String os = System.getProperty("os.name").toLowerCase(java.util.Locale.ROOT);
		String[] command = os.contains("win")
			? new String[] {"powershell", "-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = 'Massif'; $d.Filter = 'Massif|*.exe'; if ($d.ShowDialog() -eq 'OK') { $d.FileName }"}
			: os.contains("mac") ? new String[] {"osascript", "-e", "POSIX path of (choose application with prompt \"Massif\")"} : new String[] {"zenity", "--file-selection", "--title=Massif"};
		Process p = new ProcessBuilder(command).redirectErrorStream(true).start();
		String out = new String(p.getInputStream().readAllBytes()).trim();
		if (p.waitFor() != 0 || out.isEmpty()) return null;
		Path picked = Path.of(out);
		// A Mac app is a folder: its executable is inside.
		Path inApp = picked.resolve("Contents/MacOS/Massif");
		return Files.isRegularFile(inApp) ? inApp : picked;
	}

	static void chooseMassif(Path config, Path exe) throws IOException {
		JsonObject o = config(config);
		o.addProperty("massif", exe.toString());
		save(config, o);
	}
}
