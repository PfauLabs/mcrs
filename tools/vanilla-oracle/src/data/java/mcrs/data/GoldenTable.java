package mcrs.data;

import java.util.LinkedHashMap;
import java.util.Map;

final class GoldenTable {
    static final boolean KEEPS_FAILED_ROWS = false;

    private GoldenTable() {}

    static Map<String, CodecGoldens.Golden> goldens() {
        Map<String, CodecGoldens.Golden> goldens = new LinkedHashMap<>();
        goldens.put("snbt", NbtGoldens::snbt);
        goldens.put("hash_ops", NbtGoldens::hashOps);
        goldens.put("nbt_depth", NbtDepthGoldens::depth);
        goldens.put("nbt_binary", NbtBinaryGoldens::binary);
        goldens.put("text_vanilla", TextGoldens::vanilla);
        goldens.put("text_probe", TextGoldens::probe);
        goldens.put("text_nbt", TextGoldens::nbt);
        goldens.put("text_wire", TextGoldens::wire);
        goldens.put("item_plain", ItemGoldens::plain);
        goldens.put("item_nested", ItemGoldens::nested);
        goldens.put("item_predicate", ItemGoldens::predicate);
        goldens.put("item_kinds", ItemGoldens::kinds);
        goldens.put("item_holders", ItemGoldens::holders);
        goldens.put("item_registry_refs", ItemGoldens::registryRefs);
        goldens.put("item_records", ItemGoldens::records);
        goldens.put("recipe_packets", PacketGoldens::recipePackets);
        goldens.put("particles", PacketGoldens::particles);
        goldens.put("inventory_packets", PacketGoldens::inventoryPackets);
        goldens.put("join_packets", PacketGoldens::joinPackets);
        goldens.put("serverbound_game_packets", PacketGoldens::serverboundGamePackets);
        goldens.put("frames", FrameGoldens::frames);
        goldens.put("vanilla_player", PlayerGoldens::vanillaPlayer);
        goldens.put("registry_values", RegistryGoldens::registryValues);
        goldens.put("enchantment_effect_forms", EnchantmentGoldens::effectForms);
        return goldens;
    }
}
