package mcrs.capture;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;
import net.fabricmc.fabric.api.client.gametest.v1.FabricClientGameTest;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.fabricmc.fabric.api.client.gametest.v1.screenshot.TestScreenshotOptions;
import net.minecraft.client.Camera;
import net.minecraft.client.CameraType;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.phys.Vec3;

public final class SceneCapture implements FabricClientGameTest {
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().disableHtmlEscaping().create();
	private static final String PLAYER = "Capture";
	private static final int SETTLE_TICKS = 10;

	private record Pose3(double x, double y, double z, float yaw, float pitch) {
		static Pose3 of(JsonObject camera) {
			JsonArray p = camera.getAsJsonArray("position");
			return new Pose3(p.get(0).getAsDouble(), p.get(1).getAsDouble(), p.get(2).getAsDouble(),
				camera.get("yaw").getAsFloat(), camera.get("pitch").getAsFloat());
		}
	}

	private record Shot(String name, Pose3 camera, float partialTick) {}

	@Override
	public void runTest(ClientGameTestContext context) {
		Path scenes = Path.of(System.getProperty("mcrs.capture.scenes"));
		Path out = Path.of(System.getProperty("mcrs.capture.out"));
		String filter = System.getProperty("mcrs.capture.filter", "");
		try {
			Files.createDirectories(out);
			List<Path> files;
			try (var stream = Files.list(scenes)) {
				files = stream.filter(p -> p.toString().endsWith(".json")).sorted().toList();
			}
			for (Path file : files) {
				JsonObject scene = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
				String name = scene.get("name").getAsString();
				if (!filter.isEmpty() && !filter.equals(name)) {
					continue;
				}
				runScene(context, scene, scenes, out);
			}
		} catch (IOException e) {
			throw new RuntimeException(e);
		}
	}

	private static void runScene(ClientGameTestContext context, JsonObject scene, Path scenes, Path out) throws IOException {
		String name = scene.get("name").getAsString();
		JsonArray size = scene.getAsJsonArray("resolution");
		int width = size.get(0).getAsInt();
		int height = size.get(1).getAsInt();
		context.restoreDefaultGameOptions();
		applyOptions(context, scene.getAsJsonObject("options"));
		context.runOnClient(client -> {
			if (!client.gui.hud.isHidden()) {
				client.gui.hud.toggle();
			}
		});

		List<Shot> shots = new ArrayList<>();
		JsonArray frames = new JsonArray();
		JsonArray observations = new JsonArray();
		List<JsonObject> tints = new ArrayList<>();
		TintLog.start();
		try (TestSingleplayerContext world = context.worldBuilder().create()) {
			settle(context, world);
			world.getServer().runCommand("gamemode spectator " + PLAYER);
			context.runOnClient(client -> EntityLog.start());
			for (JsonElement element : scene.getAsJsonArray("script")) {
				JsonObject step = element.getAsJsonObject();
				if (step.has("command")) {
					world.getServer().runCommand(step.get("command").getAsString());
				} else if (step.has("commands")) {
					for (JsonElement command : step.getAsJsonArray("commands")) {
						world.getServer().runCommand(command.getAsString());
					}
				} else if (step.has("wait")) {
					context.waitTicks(step.get("wait").getAsInt());
				} else if (step.has("step")) {
					stepTicks(context, world, step.get("step").getAsInt());
				} else if (step.has("pose")) {
					setPose(world, step.getAsJsonObject("pose"));
					context.waitTicks(SETTLE_TICKS);
				} else if (step.has("hud")) {
					boolean visible = step.get("hud").getAsBoolean();
					context.runOnClient(client -> {
						if (client.gui.hud.isHidden() == visible) {
							client.gui.hud.toggle();
						}
					});
				} else if (step.has("close_screen")) {
					context.setScreen(() -> null);
					context.waitTicks(2);
				} else if (step.has("press_key")) {
					String binding = step.get("press_key").getAsString();
					context.getInput().pressKey(options -> keyMapping(options, binding));
					context.waitTicks(2);
				} else if (step.has("add_entity")) {
					context.runOnClient(client -> EntityProbe.add(client, step.getAsJsonObject("add_entity")));
				} else if (step.has("set_entity_data")) {
					context.runOnClient(client -> EntityProbe.data(client, step.getAsJsonObject("set_entity_data")));
				} else if (step.has("observe")) {
					float pt = step.has("partial_tick") ? step.get("partial_tick").getAsFloat() : 1.0F;
					JsonObject row = new JsonObject();
					row.add("observation", step.get("observe"));
					boolean swings = context.computeOnClient(client -> client.player.isSwinging());
					row.addProperty("arm_swings", swings);
					row.add("entities", context.computeOnClient(client -> EntityProbe.shown(client, pt)));
					observations.add(row);
				} else if (step.has("entity_types")) {
					JsonObject types = new JsonObject();
					types.addProperty("version", System.getProperty("mcrs.capture.version"));
					types.add("types", context.computeOnClient(EntityProbe::types));
					Files.writeString(out.resolve(name + "." + step.get("entity_types").getAsString() + ".types.json"), GSON.toJson(types) + "\n");
				} else if (step.has("options")) {
					applyOptions(context, step.getAsJsonObject("options"));
				} else if (step.has("resource_packs")) {
					useResourcePacks(context, scenes.resolve("packs"), step.getAsJsonArray("resource_packs"));
				} else if (step.has("press_debug_key")) {
					String binding = step.get("press_debug_key").getAsString();
					context.getInput().holdKey(options -> keyMapping(options, "key.debug.modifier"));
					context.getInput().pressKey(options -> keyMapping(options, binding));
					context.getInput().releaseKey(options -> keyMapping(options, "key.debug.modifier"));
				} else if (step.has("send_chunk")) {
					ChunkProbe.send(world, step.getAsJsonArray("send_chunk"), step.get("biome").getAsString());
				} else if (step.has("forget_chunk")) {
					context.runOnClient(client -> ChunkProbe.forget(client, step.getAsJsonArray("forget_chunk")));
				} else if (step.has("observe_tints")) {
					context.waitTicks(SETTLE_TICKS * 4);
					world.getConnection().waitForChunksRender(false);
					tints.add(context.computeOnClient(client ->
						TintLog.observe(client, step.get("observe_tints").getAsString(), step.getAsJsonArray("blocks"))));
				} else if (step.has("observe_first_images")) {
					settle(context, world);
					world.getConnection().waitForChunksRender();
					tints.add(context.computeOnClient(client ->
						TintLog.firstImages(client, step.get("observe_first_images").getAsString())));
				} else if (step.has("camera_mode")) {
					setCameraMode(context, step.get("camera_mode").getAsString());
				} else if (step.has("camera")) {
					placeCamera(context, world, Pose3.of(step.getAsJsonObject("camera")));
				} else if (step.has("capture")) {
					float pt = step.has("partial_tick") ? step.get("partial_tick").getAsFloat() : 1.0F;
					Pose3 camera = Pose3.of(step.getAsJsonObject("at"));
					placeCamera(context, world, camera);
					String frame = step.get("capture").getAsString();
					frames.add(capture(context, out, name + "." + frame, width, height, pt));
					shots.add(new Shot(frame, camera, pt));
				} else {
					throw new IllegalArgumentException(name + ": unknown step " + step);
				}
			}
			context.runOnClient(client -> EntityLog.stop());
			world.getServer().runCommand("tp @e[type=!player] 0 -60 5000");
			context.waitTicks(SETTLE_TICKS * 2);
			for (Shot shot : shots) {
				placeCamera(context, world, shot.camera());
				frames.add(capture(context, out, name + "." + shot.name() + ".background", width, height, shot.partialTick()));
			}
		}

		JsonObject records = new JsonObject();
		records.addProperty("scene", name);
		records.addProperty("version", System.getProperty("mcrs.capture.version"));
		records.add("frames", frames);
		Files.writeString(out.resolve(name + ".records.json"), GSON.toJson(records) + "\n");

		if (!observations.isEmpty()) {
			JsonObject observed = new JsonObject();
			observed.addProperty("scene", name);
			observed.addProperty("version", System.getProperty("mcrs.capture.version"));
			observed.add("observations", observations);
			Files.writeString(out.resolve(name + ".observations.json"), GSON.toJson(observed) + "\n");
		}

		if (!tints.isEmpty()) {
			Files.writeString(out.resolve(name + ".tints.json"), tintLines(name, tints));
		}

		JsonObject packets = new JsonObject();
		packets.addProperty("scene", name);
		packets.addProperty("version", System.getProperty("mcrs.capture.version"));
		packets.add("packets", EntityLog.packets());
		Files.writeString(out.resolve(name + ".packets.json"), GSON.toJson(packets) + "\n");

		JsonObject ticks = new JsonObject();
		ticks.addProperty("scene", name);
		ticks.addProperty("version", System.getProperty("mcrs.capture.version"));
		ticks.add("updates", EntityLog.ticks());
		Files.writeString(out.resolve(name + ".entity_ticks.json"), GSON.toJson(ticks) + "\n");
	}

	private static void applyOptions(ClientGameTestContext context, JsonObject options) throws IOException {
		context.<IOException>runOnClient(client -> {
			client.options.save();
			Path file = client.gameDirectory.toPath().resolve("options.txt");
			Map<String, String> lines = new LinkedHashMap<>();
			for (String line : Files.readAllLines(file)) {
				int colon = line.indexOf(':');
				if (colon > 0) {
					lines.put(line.substring(0, colon), line.substring(colon + 1));
				}
			}
			for (Map.Entry<String, JsonElement> option : options.entrySet()) {
				lines.put(option.getKey(), option.getValue().getAsString());
			}
			List<String> text = new ArrayList<>();
			lines.forEach((key, value) -> text.add(key + ":" + value));
			Files.write(file, text);
			client.options.load();
			client.options.save();
		});
	}

	private static KeyMapping keyMapping(Options options, String name) {
		for (KeyMapping mapping : options.keyMappings) {
			if (mapping.getName().equals(name)) {
				return mapping;
			}
		}
		throw new IllegalArgumentException("no key binding " + name);
	}

	private static void useResourcePacks(ClientGameTestContext context, Path packs, JsonArray names) throws IOException {
		context.<IOException>runOnClient(client -> {
			PackRepository repository = client.getResourcePackRepository();
			for (JsonElement name : names) {
				Path from = packs.resolve(name.getAsString());
				Path to = client.getResourcePackDirectory().resolve(name.getAsString());
				try (var files = Files.walk(from)) {
					for (Path file : files.filter(Files::isRegularFile).toList()) {
						Path copy = to.resolve(from.relativize(file).toString());
						Files.createDirectories(copy.getParent());
						Files.copy(file, copy, StandardCopyOption.REPLACE_EXISTING);
					}
				}
			}
			repository.reload();
			for (String id : List.copyOf(repository.getSelectedIds())) {
				if (id.startsWith("file/")) {
					repository.removePack(id);
				}
			}
			for (JsonElement name : names) {
				if (!repository.addPack("file/" + name.getAsString())) {
					throw new IllegalStateException("no resource pack " + name);
				}
			}
			client.options.updateResourcePacks(repository);
		});
		context.waitFor(client -> client.gui.overlay() == null);
	}

	private static String tintLines(String name, List<JsonObject> observations) {
		Gson compact = new GsonBuilder().serializeNulls().disableHtmlEscaping().create();
		List<String> rows = new ArrayList<>();
		for (JsonObject observation : observations) {
			JsonObject head = observation.deepCopy();
			JsonElement blocks = head.remove("blocks");
			String text = compact.toJson(head);
			if (blocks == null) {
				rows.add(text);
				continue;
			}
			List<String> lines = new ArrayList<>();
			for (JsonElement block : blocks.getAsJsonArray()) {
				lines.add(compact.toJson(block));
			}
			rows.add(text.substring(0, text.length() - 1) + ",\"blocks\":[\n" + String.join(",\n", lines) + "\n]}");
		}
		return "{\"scene\":\"" + name + "\",\"version\":\"" + System.getProperty("mcrs.capture.version")
			+ "\",\"observations\":[\n" + String.join(",\n", rows) + "\n]}\n";
	}

	private static void settle(ClientGameTestContext context, TestSingleplayerContext world) {
		world.getConnection().waitForChunksDownload();
		context.waitTicks(SETTLE_TICKS * 4);
	}

	private static void stepTicks(ClientGameTestContext context, TestSingleplayerContext world, int ticks) {
		world.getServer().runCommand("tick step " + ticks);
		world.getServer().waitFor(server -> !server.tickRateManager().isSteppingForward());
		context.waitTicks(SETTLE_TICKS);
	}

	private static void setPose(TestSingleplayerContext world, JsonObject pose) {
		UUID id = UUID.fromString(pose.get("entity").getAsString());
		Pose value = Pose.valueOf(pose.get("pose").getAsString().toUpperCase(Locale.ROOT));
		world.getServer().runOnServer(server -> {
			for (ServerLevel level : server.getAllLevels()) {
				Entity entity = level.getEntity(id);
				if (entity != null) {
					entity.setPose(value);
					return;
				}
			}
			throw new IllegalStateException("no entity " + id);
		});
	}

	private static void setCameraMode(ClientGameTestContext context, String mode) {
		CameraType type = CameraType.valueOf(mode.toUpperCase(Locale.ROOT));
		context.runOnClient(client -> client.options.setCameraType(type));
		context.waitTicks(SETTLE_TICKS);
	}

	private static void placeCamera(ClientGameTestContext context, TestSingleplayerContext world, Pose3 camera) {
		double eye = world.getServer().computeOnServer(server -> (double) server.getPlayerList().getPlayerByName(PLAYER).getEyeHeight());
		world.getServer().runCommand(String.format(Locale.ROOT, "tp %s %.4f %.4f %.4f %.4f %.4f",
			PLAYER, camera.x(), camera.y() - eye, camera.z(), camera.yaw(), camera.pitch()));
		context.waitTicks(SETTLE_TICKS);
		settle(context, world);
	}

	private static JsonObject capture(ClientGameTestContext context, Path out, String file, int width, int height, float pt) {
		JsonObject frame = context.computeOnClient(client -> record(client, file, pt));
		context.takeScreenshot(TestScreenshotOptions.of(file)
			.disableCounterPrefix()
			.withSize(width, height)
			.withDeltaTicks(pt)
			.withDestinationDir(out));
		return frame;
	}

	private static JsonObject record(Minecraft client, String file, float pt) {
		JsonObject frame = new JsonObject();
		frame.addProperty("image", file + ".png");
		Camera camera = client.gameRenderer.mainCamera();
		JsonObject view = new JsonObject();
		view.add("position", vector(camera.position()));
		view.addProperty("yaw", camera.yRot());
		view.addProperty("pitch", camera.xRot());
		view.addProperty("fov", camera.getFov());
		view.addProperty("partial_tick", pt);
		frame.add("camera", view);

		JsonArray entities = new JsonArray();
		for (Entity entity : client.level.entitiesForRendering()) {
			if (entity == client.player) {
				continue;
			}
			boolean frozen = client.level.tickRateManager().isEntityFrozen(entity);
			float t = frozen ? 1.0F : pt;
			JsonObject e = new JsonObject();
			e.addProperty("id", entity.getUUID().toString());
			e.addProperty("type", BuiltInRegistries.ENTITY_TYPE.getKey(entity.getType()).toString());
			e.addProperty("frozen", frozen);
			e.addProperty("partial_tick", t);
			e.add("position", vector(entity.getPosition(t)));
			e.addProperty("age", entity.tickCount);
			e.addProperty("pose", entity.getPose().name().toLowerCase(Locale.ROOT));
			e.addProperty("invisible", entity.isInvisible());
			e.addProperty("head_pitch", entity.getXRot(t));
			if (entity instanceof LivingEntity living) {
				e.addProperty("body_yaw", lerpDegrees(t, living.yBodyRotO, living.yBodyRot));
				e.addProperty("head_yaw", lerpDegrees(t, living.yHeadRotO, living.yHeadRot));
				e.addProperty("walk_position", living.walkAnimation.position(t));
				e.addProperty("walk_speed", living.walkAnimation.speed(t));
				e.addProperty("hurt_time", living.hurtTime);
				e.addProperty("death_time", living.deathTime);
				e.addProperty("baby", living.isBaby());
			}
			Facts.add(entity, entity.tickCount + t, e);
			entities.add(e);
		}
		frame.add("entities", entities);
		return frame;
	}

	private static float lerpDegrees(float t, float from, float to) {
		float delta = to - from;
		while (delta < -180.0F) {
			delta += 360.0F;
		}
		while (delta >= 180.0F) {
			delta -= 360.0F;
		}
		return from + t * delta;
	}

	private static JsonArray vector(Vec3 v) {
		JsonArray array = new JsonArray();
		array.add(v.x);
		array.add(v.y);
		array.add(v.z);
		return array;
	}
}
