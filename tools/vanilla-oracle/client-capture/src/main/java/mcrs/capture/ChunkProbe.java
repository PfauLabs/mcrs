package mcrs.capture;

import com.google.gson.JsonArray;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.minecraft.client.Minecraft;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.chunk.LevelChunk;

final class ChunkProbe {
	private ChunkProbe() {}

	static void send(TestSingleplayerContext world, JsonArray position, String biome) {
		world.getServer().runOnServer(server -> {
			ServerPlayer player = server.getPlayerList().getPlayers().getFirst();
			ServerLevel level = player.level();
			LevelChunk chunk = level.getChunk(position.get(0).getAsInt(), position.get(1).getAsInt());
			Holder<Biome> holder = level.registryAccess().lookupOrThrow(Registries.BIOME)
				.getOrThrow(ResourceKey.create(Registries.BIOME, Identifier.parse(biome)));
			chunk.fillBiomes((x, y, z) -> holder);
			player.connection.send(new ClientboundLevelChunkWithLightPacket(chunk, level.getLightEngine(), null, null));
		});
		world.getConnection().waitForClientboundPackets();
	}

	static void forget(Minecraft client, JsonArray position) {
		ChunkPos chunk = new ChunkPos(position.get(0).getAsInt(), position.get(1).getAsInt());
		client.getConnection().handleForgetLevelChunk(new ClientboundForgetLevelChunkPacket(chunk));
	}
}
