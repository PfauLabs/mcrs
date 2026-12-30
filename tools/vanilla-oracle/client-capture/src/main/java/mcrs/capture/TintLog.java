package mcrs.capture;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.geom.builders.UVPair;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.chunk.RenderSectionRegion;
import net.minecraft.client.renderer.state.level.PlayerRenderState;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import net.minecraft.client.resources.model.geometry.BakedQuad;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.SectionPos;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.material.Fluids;

public final class TintLog {
	private record Face(BakedQuad quad, int color, boolean fluid) {}

	private record Mesh(Map<Integer, List<Face>> faces, int request) {}

	private record Layer(String source, int tintIndex, int color) implements Comparable<Layer> {
		@Override
		public int compareTo(Layer other) {
			int bySource = this.source.compareTo(other.source);
			int byIndex = Integer.compare(this.tintIndex, other.tintIndex);
			return bySource != 0 ? bySource : byIndex != 0 ? byIndex : Integer.compare(this.color, other.color);
		}
	}

	private static final ThreadLocal<Map<Integer, List<Face>>> OPEN = new ThreadLocal<>();
	private static final Map<Long, Mesh> MESHES = new ConcurrentHashMap<>();
	private static final Map<Long, Boolean> FIRST_HAS_NEIGHBOURS = new ConcurrentHashMap<>();
	private static final Map<RenderSectionRegion, Integer> REQUESTS = new ConcurrentHashMap<>();
	private static final Map<Long, Integer> OBSERVED_REQUESTS = new HashMap<>();
	private static int requests;

	private TintLog() {}

	static void start() {
		MESHES.clear();
		FIRST_HAS_NEIGHBOURS.clear();
		REQUESTS.clear();
		OBSERVED_REQUESTS.clear();
	}

	public static void request(ClientLevel level, long section, RenderSectionRegion region) {
		REQUESTS.put(region, ++requests);
		FIRST_HAS_NEIGHBOURS.computeIfAbsent(section, node -> hasNeighbours(level, SectionPos.x(node), SectionPos.z(node)));
	}

	public static void begin() {
		OPEN.set(new HashMap<>());
	}

	public static void face(float x, float y, float z, BakedQuad quad, int color, boolean fluid) {
		int cell = cell(Math.round(x), Math.round(y), Math.round(z));
		OPEN.get().computeIfAbsent(cell, key -> new ArrayList<>()).add(new Face(quad, color, fluid));
	}

	public static void end(SectionPos section, RenderSectionRegion region) {
		Map<Integer, List<Face>> faces = OPEN.get();
		OPEN.remove();
		Integer request = REQUESTS.remove(region);
		if (request != null) {
			MESHES.merge(
				section.asLong(), new Mesh(faces, request), (old, made) -> made.request() > old.request() ? made : old
			);
		}
	}

	static JsonObject observe(Minecraft client, String name, JsonArray boxes) {
		JsonObject out = new JsonObject();
		out.addProperty("observation", name);
		out.addProperty("radius", client.options.biomeBlendRadius().get());
		PlayerRenderState.WaterOverlay overlay =
			client.gameRenderer.gameRenderState().levelRenderState.playerRenderState.waterOverlay;
		if (overlay != null) {
			out.addProperty("view_overlay", String.format(Locale.ROOT, "%08X", overlay.color()));
		}
		TextureAtlasSprite waterOverlay = client.getModelManager().getFluidStateModelSet()
			.get(Fluids.WATER.defaultFluidState()).overlayMaterial().sprite();
		JsonArray blocks = new JsonArray();
		boolean compiledAgain = true;
		for (JsonElement element : boxes) {
			JsonArray box = element.getAsJsonArray();
			int last = box.size() == 3 ? 0 : 3;
			for (BlockPos pos : BlockPos.betweenClosed(
				box.get(0).getAsInt(), box.get(1).getAsInt(), box.get(2).getAsInt(),
				box.get(last).getAsInt(), box.get(last + 1).getAsInt(), box.get(last + 2).getAsInt()
			)) {
				long section = SectionPos.asLong(pos);
				Mesh mesh = MESHES.get(section);
				if (mesh == null) {
					throw new IllegalStateException(name + ": the client has no mesh of the section of " + pos);
				}
				compiledAgain &= mesh.request() != OBSERVED_REQUESTS.getOrDefault(section, 0);
				blocks.add(block(client.level, pos, mesh, waterOverlay));
			}
		}
		MESHES.forEach((section, mesh) -> OBSERVED_REQUESTS.put(section, mesh.request()));
		if (!blocks.isEmpty()) {
			out.addProperty("compiled_again", compiledAgain);
			out.add("blocks", blocks);
		}
		return out;
	}

	static JsonObject firstImages(Minecraft client, String name) {
		ChunkPos centre = client.player.chunkPosition();
		int reach = client.options.getEffectiveRenderDistance() + 3;
		int incomplete = 0;
		for (int x = centre.x() - reach; x <= centre.x() + reach; x++) {
			for (int z = centre.z() - reach; z <= centre.z() + reach; z++) {
				if (client.level.getChunkSource().hasChunk(x, z) && !hasNeighbours(client.level, x, z)) {
					incomplete++;
				}
			}
		}
		JsonObject out = new JsonObject();
		out.addProperty("observation", name);
		out.addProperty("held_chunks_without_eight_neighbours", incomplete);
		out.addProperty("first_images", FIRST_HAS_NEIGHBOURS.size());
		out.addProperty(
			"first_images_without_eight_neighbours", FIRST_HAS_NEIGHBOURS.values().stream().filter(held -> !held).count()
		);
		return out;
	}

	private static JsonArray block(ClientLevel level, BlockPos pos, Mesh mesh, TextureAtlasSprite waterOverlay) {
		Map<Layer, StringBuilder> layers = new TreeMap<>();
		for (Face face : mesh.faces().getOrDefault(cell(pos.getX() & 15, pos.getY() & 15, pos.getZ() & 15), List.of())) {
			String source = !face.fluid() ? "block" : inside(face.quad(), waterOverlay) ? "fluid_overlay" : "fluid";
			int tintIndex = face.fluid() ? -1 : face.quad().materialInfo().tintIndex();
			layers.computeIfAbsent(new Layer(source, tintIndex, face.color()), key -> new StringBuilder())
				.append(letter(face.quad().direction()));
		}
		JsonArray faces = new JsonArray();
		layers.forEach((layer, directions) -> {
			JsonArray row = new JsonArray();
			row.add(layer.source());
			row.add(layer.tintIndex() < 0 ? JsonNull.INSTANCE : new JsonPrimitive(layer.tintIndex()));
			row.add(directions.chars().sorted()
				.collect(StringBuilder::new, StringBuilder::appendCodePoint, StringBuilder::append).toString());
			row.add(String.format(Locale.ROOT, "%08X", layer.color()));
			faces.add(row);
		});
		JsonArray out = new JsonArray();
		out.add(pos.getX());
		out.add(pos.getY());
		out.add(pos.getZ());
		out.add(BlockStateParser.serialize(level.getBlockState(pos)));
		out.add(faces);
		return out;
	}

	private static boolean inside(BakedQuad quad, TextureAtlasSprite sprite) {
		for (int vertex = 0; vertex < BakedQuad.VERTEX_COUNT; vertex++) {
			float u = UVPair.unpackU(quad.packedUV(vertex));
			float v = UVPair.unpackV(quad.packedUV(vertex));
			if (u < sprite.getU0() || u > sprite.getU1() || v < sprite.getV0() || v > sprite.getV1()) {
				return false;
			}
		}
		return true;
	}

	private static boolean hasNeighbours(ClientLevel level, int x, int z) {
		for (int dx = -1; dx <= 1; dx++) {
			for (int dz = -1; dz <= 1; dz++) {
				if (!level.getChunkSource().hasChunk(x + dx, z + dz)) {
					return false;
				}
			}
		}
		return true;
	}

	private static char letter(Direction direction) {
		return direction.getName().charAt(0);
	}

	private static int cell(int x, int y, int z) {
		return y << 8 | z << 4 | x;
	}
}
