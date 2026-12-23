/*
 * Massif Link: the live link between Minecraft and Massif.
 * Copyright (C) 2026 Archietect
 * Copyright (C) 2026 the Massif contributors
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package massif.mod;

import net.fabricmc.api.ModInitializer;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerTickEvents;
import net.fabricmc.fabric.api.networking.v1.PayloadTypeRegistry;
import net.fabricmc.fabric.api.networking.v1.ServerPlayConnectionEvents;
import net.fabricmc.fabric.api.networking.v1.ServerPlayNetworking;

/** Fabric's entry point: its events and its network, handed to the mod. The mod is the game's own (its environment is {@code client}): a dedicated server does not load it, and a world's side asks nothing of anyone but the player whose world it is. */
public class FabricMod implements ModInitializer {
	@Override
	public void onInitialize() {
		PayloadTypeRegistry.serverboundPlay().registerLarge(Net.ToServer.TYPE, Net.ToServer.CODEC, Net.MAX);
		PayloadTypeRegistry.clientboundPlay().registerLarge(Net.ToClient.TYPE, Net.ToClient.CODEC, Net.MAX);
		Net.modded = p -> ServerPlayNetworking.canSend(p, Net.ToClient.TYPE);
		Net.toClient = ServerPlayNetworking::send;
		ServerLifecycleEvents.SERVER_STARTED.register(MassifServer::started);
		ServerLifecycleEvents.SERVER_STOPPED.register(server -> MassifServer.stopped());
		ServerTickEvents.END_SERVER_TICK.register(MassifServer::heartbeat);
		ServerPlayConnectionEvents.JOIN.register((handler, sender, server) -> MassifServer.state(handler.player, null));
		ServerPlayConnectionEvents.DISCONNECT.register((handler, server) -> MassifServer.left(handler.player));
		ServerPlayNetworking.registerGlobalReceiver(Net.ToServer.TYPE, (m, ctx) -> MassifServer.receive(ctx.player(), m.body()));
	}
}
