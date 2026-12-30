package mcrs.data;

import java.io.ByteArrayInputStream;
import java.io.DataInputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.nbt.NbtAccounter;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.Tag;
import net.minecraft.resources.RegistryDataLoader;

final class RegistryBodies {
    private RegistryBodies() {}

    @SuppressWarnings({"unchecked", "rawtypes"})
    static void write(final Path current, final Path output) throws Exception {
        Map<String, com.mojang.serialization.Codec> codecs = new LinkedHashMap<>();
        for (RegistryDataLoader.RegistryData<?> data : RegistryDataLoader.SYNCHRONIZED_REGISTRIES) {
            codecs.put(data.key().identifier().toString(), data.elementCodec());
        }
        StringBuilder out = new StringBuilder();
        CodecGoldens.withSession(session -> {
            for (String line : Files.readAllLines(current, StandardCharsets.UTF_8)) {
                String[] parts = line.split(" ");
                if (parts.length != 3) {
                    continue;
                }
                com.mojang.serialization.Codec codec = codecs.get(parts[0]);
                String result;
                if (codec == null) {
                    result = "no synchronized registry";
                } else {
                    Tag tag = NbtIo.readAnyTag(
                        new DataInputStream(new ByteArrayInputStream(CodecGoldens.HEX.parseHex(parts[2]))),
                        NbtAccounter.unlimitedHeap()
                    );
                    com.mojang.serialization.DataResult<?> parsed = codec.parse(session.nbt(), tag);
                    result = parsed
                        .error().map(error -> "error " + ((com.mojang.serialization.DataResult.Error<?>) error).message())
                        .orElseGet(() -> "ok " + codec.encodeStart(session.nbt(), parsed.getOrThrow()).result().map(Object::toString).orElse(""));
                }
                out.append(parts[0]).append(' ').append(parts[1]).append(' ').append(result.replace('\n', ' ')).append('\n');
            }
        });
        Files.writeString(output, out.toString(), StandardCharsets.UTF_8);
    }
}
