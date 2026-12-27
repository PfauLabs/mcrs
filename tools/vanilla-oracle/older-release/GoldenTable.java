package mcrs.data;

import java.util.Map;

final class GoldenTable {
    static final boolean KEEPS_FAILED_ROWS = true;

    private GoldenTable() {}

    static Map<String, CodecGoldens.Golden> goldens() {
        return Map.of(
            "item_plain", ItemGoldens::plain,
            "registry_bodies", RegistryBodies::write,
            "block_facts", BlockFacts::write
        );
    }
}
