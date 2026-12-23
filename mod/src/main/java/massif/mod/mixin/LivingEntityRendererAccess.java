/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;

/** How a player's body is turned and scaled as the game draws it (lying, swimming, gliding), for Massif's live players (see {@code Players}). */
@Mixin(LivingEntityRenderer.class)
public interface LivingEntityRendererAccess {
	@Invoker("setupRotations")
	void massif$setupRotations(LivingEntityRenderState state, PoseStack pose, float bodyRot, float scale);

	@Invoker("scale")
	void massif$scale(LivingEntityRenderState state, PoseStack pose);
}
