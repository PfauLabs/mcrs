package mcrs.data;

import com.google.gson.JsonParser;
import com.mojang.serialization.DataResult;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.nbt.Tag;
import net.minecraft.world.item.enchantment.EnchantmentEffectComponents;

final class EnchantmentGoldens {
    private EnchantmentGoldens() {}

    static void effectForms(final Path current, final Path output) throws Exception {
        List<String> cases = Files.readAllLines(current, StandardCharsets.UTF_8);
        CodecGoldens.withSession(session -> {
            List<String> out = new ArrayList<>();
            for (String line : cases) {
                if (line.isBlank()) {
                    continue;
                }
                String json = line.split("\t", 2)[0];
                DataResult<DataComponentMap> read = read(session, json);
                if (read.isError()) {
                    System.out.println("refused " + json + ": " + read.error().orElseThrow().message());
                    out.add(json + "\trefused");
                    continue;
                }
                Tag tag = EnchantmentEffectComponents.CODEC.encodeStart(session.nbt(), read.getOrThrow())
                    .getOrThrow(message -> new IllegalStateException("failed to encode " + json + ": " + message));
                out.add(json + "\taccepted\t" + tag);
            }
            CodecGoldens.writeLines(output, out);
        });
    }

    private static DataResult<DataComponentMap> read(final CodecGoldens.Session session, final String json) {
        try {
            return EnchantmentEffectComponents.CODEC.parse(session.json(), JsonParser.parseString(json));
        } catch (IllegalArgumentException failure) {
            return DataResult.error(failure::getMessage);
        }
    }
}
