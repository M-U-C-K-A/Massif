/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** A screen of the link: drawn under and over its buttons, whatever the game's version passes to draw with. */
abstract class MassifScreen extends Screen {
	MassifScreen(Component title) {
		super(title);
	}

	/** Drawn before the buttons. */
	void under(GuiGraphicsExtractor g) {
	}

	/** Drawn after the buttons. */
	void over(GuiGraphicsExtractor g) {
	}

	@Override
	public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
		under(g);
		super.extractRenderState(g, mouseX, mouseY, partialTick);
		over(g);
	}

	/** Shows a button, or hides it. */
	static void show(AbstractWidget w, boolean shown) {
		w.visible = shown;
	}

	@Override
	public boolean isPauseScreen() {
		return false;
	}
}
