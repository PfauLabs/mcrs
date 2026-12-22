package mcrs.capture;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import com.mojang.math.Transformation;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.Direction;
import net.minecraft.core.Holder;
import net.minecraft.core.Rotations;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.game.ClientboundAddEntityPacket;
import net.minecraft.network.protocol.game.ClientboundSetEntityDataPacket;
import net.minecraft.network.syncher.EntityDataSerializer;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.Display;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.joml.Quaternionf;
import org.joml.Quaternionfc;
import org.joml.Vector3f;
import org.joml.Vector3fc;

final class EntityProbe {
	private EntityProbe() {}

	static void add(Minecraft client, JsonObject step) {
		int id = step.get("entity").getAsInt();
		JsonArray p = step.getAsJsonArray("position");
		client.getConnection().handleAddEntity(new ClientboundAddEntityPacket(
			id,
			new UUID(0, id),
			p.get(0).getAsDouble(),
			p.get(1).getAsDouble(),
			p.get(2).getAsDouble(),
			number(step, "pitch"),
			number(step, "yaw"),
			BuiltInRegistries.ENTITY_TYPE.getValue(Identifier.parse(step.get("type").getAsString())),
			(int) number(step, "data"),
			Vec3.ZERO,
			number(step, "head_yaw")));
	}

	static void data(Minecraft client, JsonObject step) {
		int id = step.get("entity").getAsInt();
		SynchedEntityData.DataItem<?>[] items = items(client.level.getEntity(id));
		List<SynchedEntityData.DataValue<?>> values = new ArrayList<>();
		for (JsonElement element : step.getAsJsonArray("values")) {
			JsonArray pair = element.getAsJsonArray();
			values.add(value(items[pair.get(0).getAsInt()], pair.get(1)));
		}
		client.getConnection().handleSetEntityData(new ClientboundSetEntityDataPacket(id, values));
	}

	static JsonArray types(Minecraft client) {
		JsonArray rows = new JsonArray();
		for (Entity entity : client.level.entitiesForRendering()) {
			if (entity == client.player) {
				continue;
			}
			EntityType<?> type = entity.getType();
			JsonObject row = new JsonObject();
			row.addProperty("entity", entity.getId());
			row.addProperty("id", BuiltInRegistries.ENTITY_TYPE.getKey(type).toString());
			row.addProperty("width", type.getDimensions().width());
			row.addProperty("height", type.getDimensions().height());
			row.addProperty("eye_height", type.getDimensions().eyeHeight());
			row.addProperty("fire_immune", type.fireImmune());
			row.addProperty("tracking_range_chunks", type.clientTrackingRange());
			row.addProperty("update_interval", type.updateInterval());
			row.addProperty("sends_velocity", type.trackDeltas());
			row.add("data", entries(client, entity));
			rows.add(row);
		}
		return rows;
	}

	static JsonArray shown(Minecraft client, float partialTick) {
		JsonArray rows = new JsonArray();
		for (Entity entity : client.level.entitiesForRendering()) {
			if (entity == client.player) {
				continue;
			}
			JsonObject row = new JsonObject();
			row.addProperty("entity", entity.getId());
			row.addProperty("type", BuiltInRegistries.ENTITY_TYPE.getKey(entity.getType()).toString());
			row.add("position", numbers(entity.getX(), entity.getY(), entity.getZ()));
			row.addProperty("yaw", entity.getYRot());
			row.addProperty("pitch", entity.getXRot());
			AABB box = entity.getBoundingBox();
			row.add("box", numbers(box.minX, box.minY, box.minZ, box.maxX, box.maxY, box.maxZ));
			if (entity instanceof LivingEntity living) {
				row.addProperty("body_yaw", living.yBodyRot);
				row.addProperty("head_yaw", living.yHeadRot);
				row.addProperty("health", living.getHealth());
				row.addProperty("max_health", living.getMaxHealth());
				row.addProperty("dying", living.isDeadOrDying());
				row.addProperty("death_time", living.deathTime);
			}
			if (entity instanceof Display display) {
				row.add("shown", shown(display, partialTick));
			}
			rows.add(row);
		}
		return rows;
	}

	private static JsonElement shown(Display display, float partialTick) {
		Display.RenderState state = display.renderState();
		if (state == null) {
			return JsonNull.INSTANCE;
		}
		JsonObject shown = new JsonObject();
		float progress = display.calculateInterpolationProgress(partialTick);
		Transformation transformation = state.transformation().get(progress);
		shown.addProperty("progress", progress);
		shown.add("translation", vector(transformation.translation()));
		shown.add("scale", vector(transformation.scale()));
		Quaternionfc left = transformation.leftRotation();
		shown.add("left_rotation", numbers(left.x(), left.y(), left.z(), left.w()));
		shown.addProperty("brightness", state.brightnessOverride());
		shown.addProperty("shadow_radius", state.shadowRadius().get(progress));
		shown.addProperty("shadow_strength", state.shadowStrength().get(progress));
		if (display instanceof Display.TextDisplay text && text.textRenderState() != null) {
			shown.addProperty("text", text.textRenderState().text().getString());
			shown.addProperty("text_opacity", text.textRenderState().textOpacity().get(progress));
			shown.addProperty("background", text.textRenderState().backgroundColor().get(progress));
		}
		if (display instanceof Display.BlockDisplay block && block.blockRenderState() != null) {
			shown.addProperty("block", BlockStateParser.serialize(block.blockRenderState().blockState()));
		}
		return shown;
	}

	private static JsonArray entries(Minecraft client, Entity entity) {
		JsonArray rows = new JsonArray();
		for (SynchedEntityData.DataItem<?> item : items(entity)) {
			JsonObject row = new JsonObject();
			row.addProperty("index", item.getAccessor().id());
			row.addProperty("wire_type", EntityDataSerializers.getSerializedId(item.getAccessor().serializer()));
			Object initial = field(SynchedEntityData.DataItem.class, "initialValue", item);
			row.add("default", json(initial));
			row.addProperty("default_bytes", bytes(client, item.getAccessor().serializer(), initial));
			if (!initial.equals(item.getValue())) {
				row.add("value", json(item.getValue()));
				row.addProperty("value_bytes", bytes(client, item.getAccessor().serializer(), item.getValue()));
			}
			rows.add(row);
		}
		return rows;
	}

	@SuppressWarnings("unchecked")
	private static <T> String bytes(Minecraft client, EntityDataSerializer<T> serializer, Object value) {
		RegistryFriendlyByteBuf buffer = new RegistryFriendlyByteBuf(Unpooled.buffer(), client.level.registryAccess());
		serializer.codec().encode(buffer, (T) value);
		return ByteBufUtil.hexDump(buffer);
	}

	private static JsonElement json(Object value) {
		return switch (value) {
			case Boolean b -> new com.google.gson.JsonPrimitive(b);
			case Number n -> new com.google.gson.JsonPrimitive(n);
			case Optional<?> o -> o.isEmpty() ? JsonNull.INSTANCE : json(o.get());
			case Component c -> new com.google.gson.JsonPrimitive(c.getString());
			case ItemStack s -> new com.google.gson.JsonPrimitive(
				s.isEmpty() ? "empty" : s.getCount() + " " + BuiltInRegistries.ITEM.getKey(s.getItem()));
			case BlockState s -> new com.google.gson.JsonPrimitive(BlockStateParser.serialize(s));
			case Direction d -> new com.google.gson.JsonPrimitive(d.getSerializedName());
			case Pose p -> new com.google.gson.JsonPrimitive(p.getSerializedName());
			case Rotations r -> numbers(r.x(), r.y(), r.z());
			case Vector3fc v -> vector(v);
			case Quaternionfc q -> numbers(q.x(), q.y(), q.z(), q.w());
			case Holder<?> h -> new com.google.gson.JsonPrimitive(h.getRegisteredName());
			case List<?> l when l.isEmpty() -> new JsonArray();
			default -> throw new IllegalArgumentException("no text for a value of the wire");
		};
	}

	@SuppressWarnings("unchecked")
	private static <T> SynchedEntityData.DataValue<T> value(SynchedEntityData.DataItem<T> item, JsonElement json) {
		return SynchedEntityData.DataValue.create(item.getAccessor(), (T) parse(item.getValue(), json));
	}

	private static Object parse(Object current, JsonElement json) {
		return switch (current) {
			case Boolean b -> json.getAsBoolean();
			case Byte b -> json.getAsByte();
			case Integer i -> json.getAsInt();
			case Float f -> json.getAsFloat();
			case Optional<?> o -> Optional.of(Component.literal(json.getAsString()));
			case Component c -> Component.literal(json.getAsString());
			case ItemStack s -> new ItemStack(BuiltInRegistries.ITEM.getValue(Identifier.parse(json.getAsString())));
			case BlockState s -> block(json.getAsString());
			case Direction d -> Direction.byName(json.getAsString());
			case Rotations r -> new Rotations(at(json, 0), at(json, 1), at(json, 2));
			case Vector3fc v -> new Vector3f(at(json, 0), at(json, 1), at(json, 2));
			case Quaternionfc q -> new Quaternionf(at(json, 0), at(json, 1), at(json, 2), at(json, 3));
			default -> throw new IllegalArgumentException("a scene cannot set this entry: " + json);
		};
	}

	private static BlockState block(String text) {
		try {
			return BlockStateParser.parseForBlock(BuiltInRegistries.BLOCK, text, false).blockState();
		} catch (CommandSyntaxException e) {
			throw new IllegalArgumentException(text, e);
		}
	}

	private static SynchedEntityData.DataItem<?>[] items(Entity entity) {
		return (SynchedEntityData.DataItem<?>[]) field(SynchedEntityData.class, "itemsById", entity.getEntityData());
	}

	private static Object field(Class<?> owner, String name, Object from) {
		try {
			Field field = owner.getDeclaredField(name);
			field.setAccessible(true);
			return field.get(from);
		} catch (ReflectiveOperationException e) {
			throw new IllegalStateException(e);
		}
	}

	private static float at(JsonElement json, int index) {
		return json.getAsJsonArray().get(index).getAsFloat();
	}

	private static float number(JsonObject step, String key) {
		return step.has(key) ? step.get(key).getAsFloat() : 0.0F;
	}

	private static JsonArray vector(Vector3fc v) {
		return numbers(v.x(), v.y(), v.z());
	}

	private static JsonArray numbers(Number... values) {
		JsonArray array = new JsonArray();
		for (Number value : values) {
			array.add(value);
		}
		return array;
	}
}
