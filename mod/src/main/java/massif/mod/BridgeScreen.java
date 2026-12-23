/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;

/** What G opens: the link with Massif, how its changes come into the world, and what to do with them. */
final class BridgeScreen extends MassifScreen {
	private static final int TEXT = 0xFFE6E6E6, DIM = 0xFFA0A0A0, W = 240;
	private final Bridge b;
	private Button mode, apply, discard, undo, redo, area, whole, sync, rejoin, color;

	BridgeScreen(Bridge b) {
		super(Component.translatable("massif.title"));
		this.b = b;
	}

	@Override
	protected void init() {
		int x = (width - W) / 2, y = top() + 74, half = (W - 4) / 2, quarter = (W - 12) / 4;
		mode = addRenderableWidget(Button.builder(Component.empty(), e -> b.mode(minecraft, b.mode == Bridge.Mode.LIVE ? Bridge.Mode.PREVIEW : Bridge.Mode.LIVE)).bounds(x, y, W, 20).build());
		apply = addRenderableWidget(Button.builder(Component.empty(), e -> b.applyPreview(minecraft)).bounds(x, y += 24, quarter, 20).build());
		discard = addRenderableWidget(Button.builder(Component.translatable("massif.discard"), e -> b.discardPreview(minecraft)).bounds(x + quarter + 4, y, quarter, 20).build());
		undo = addRenderableWidget(Button.builder(Component.translatable("massif.undo"), e -> b.undo(minecraft)).bounds(x + 2 * (quarter + 4), y, quarter, 20).tooltip(Tooltip.create(Component.translatable("massif.undo.tip"))).build());
		redo = addRenderableWidget(Button.builder(Component.translatable("massif.redo"), e -> b.redo(minecraft)).bounds(x + 3 * (quarter + 4), y, quarter, 20).build());
		area = addRenderableWidget(Button.builder(Component.translatable("massif.new_area"), e -> b.request(minecraft)).bounds(x, y += 24, half, 20).tooltip(Tooltip.create(Component.translatable("massif.new_area.tip"))).build());
		whole = addRenderableWidget(Button.builder(Component.translatable("massif.whole_world"), e -> b.request(minecraft, true)).bounds(x + half + 4, y, half, 20).tooltip(Tooltip.create(Component.translatable("massif.whole_world.tip", MassifServer.MOST))).build());
		sync = addRenderableWidget(Button.builder(Component.empty(), e -> b.sync(!b.sync)).bounds(x, y += 24, half, 20).tooltip(Tooltip.create(Component.translatable("massif.sync.tip"))).build());
		addRenderableWidget(Button.builder(Component.translatable("massif.launch"), e -> launch()).bounds(x + half + 4, y, half - 22, 20).tooltip(Tooltip.create(Component.translatable("massif.launch.tip"))).build());
		addRenderableWidget(Button.builder(Component.literal("▼"), e -> Compat.setScreen(minecraft, new PathScreen(this))).bounds(x + W - 20, y, 20, 20).tooltip(Tooltip.create(Component.translatable("massif.path"))).build());
		y += 24;
		addRenderableWidget(Button.builder(Component.translatable("massif.options"), e -> Compat.setScreen(minecraft, new SettingsScreen(this))).bounds(x, y, half, 20).build());
		addRenderableWidget(Button.builder(Component.translatable("massif.back"), e -> onClose()).bounds(x + half + 4, y, half, 20).build());
		rejoin = addRenderableWidget(Button.builder(Component.translatable("massif.rejoin"), e -> b.rejoin(minecraft)).bounds(x, y += 24, W, 20).build());
		// The player's colour, beside the title: painted over it.
		color = addRenderableWidget(Button.builder(Component.translatable("massif.color"), e -> Compat.setScreen(minecraft, new ColorScreen(this))).bounds((width - font.width(title)) / 2 - 17, top() - 3, 13, 13).tooltip(Tooltip.create(Component.translatable("massif.color"))).build());
		refresh();
	}

	/** Massif opened on the land it was sent; before any, the land around the player asked for, which opens it. */
	private void launch() {
		if (b.request != null) b.launch(minecraft);
		else b.request(minecraft);
	}

	private void refresh() {
		boolean live = b.mode == Bridge.Mode.LIVE, idle = !b.busy && b.request != null;
		mode.setMessage(Component.translatable(live ? "massif.mode.live" : "massif.mode.preview"));
		mode.setTooltip(Tooltip.create(Component.translatable(live ? "massif.mode.live.tip" : "massif.mode.preview.tip")));
		apply.setMessage(Component.translatable("massif.apply", b.preview.size()));
		apply.active = discard.active = idle && !b.preview.isEmpty();
		// Massif open: its own history; closed: the player's changes in the server's log.
		boolean open = b.massifOpen();
		Bridge.Standing s = Bridge.standing;
		undo.active = !b.busy && (open || s != null && s.undos() > 0);
		redo.active = !b.busy && (open || s != null && s.redos() > 0);
		area.active = whole.active = !b.asking;
		sync.setMessage(Component.translatable(b.sync ? "massif.sync.on" : "massif.sync.off"));
		show(rejoin, b.rejoin);
	}

	@Override
	public void tick() {
		refresh();
	}

	@Override
	public boolean keyPressed(KeyEvent e) {
		if (MassifClient.GOD_VIEW.matches(e)) {
			onClose();
			return true;
		}
		return super.keyPressed(e);
	}

	/** The top of the title: the status (two lines), the help (three) and the six rows of buttons below it, centred. */
	private int top() {
		return Math.max(8, (height - 74 - 6 * 24) / 2);
	}

	@Override
	void under(GuiGraphicsExtractor g) {
		int x = (width - W) / 2, top = top();
		g.centeredText(font, title, width / 2, top, TEXT);
		g.textWithWordWrap(font, b.status, x, top + 14, W, TEXT);
		g.textWithWordWrap(font, Component.translatable("massif.help"), x, top + 38, W, DIM);
	}

	@Override
	void over(GuiGraphicsExtractor g) {
		// The player's colour, which outlines their changes.
		g.fill(color.getX(), color.getY(), color.getX() + 13, color.getY() + 13, color.isHovered() || color.isFocused() ? 0xFFFFFFFF : 0xFF000000);
		g.fill(color.getX() + 2, color.getY() + 2, color.getX() + 11, color.getY() + 11, 0xFF000000 | Bridge.color());
	}
}
