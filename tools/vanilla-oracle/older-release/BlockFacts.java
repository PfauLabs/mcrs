package mcrs.data;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.VoxelShape;

final class BlockFacts {
    private BlockFacts() {}

    static void write(final Path current, final Path output) throws Exception {
        StringBuilder out = new StringBuilder();
        for (String line : Files.readAllLines(current, StandardCharsets.UTF_8)) {
            if (line.isBlank() || line.startsWith("#")) {
                continue;
            }
            out.append(line);
            String[] parts = line.split(" @", 2);
            BlockPos pos = BlockPos.ZERO;
            BlockState state;
            try {
                if (parts.length == 2) {
                    String[] xyz = parts[1].split(",");
                    pos = new BlockPos(Integer.parseInt(xyz[0]), Integer.parseInt(xyz[1]), Integer.parseInt(xyz[2]));
                }
                state = BlockStateParser.parseForBlock(BuiltInRegistries.BLOCK, parts[0], false).blockState();
            } catch (Exception e) {
                out.append(" error ").append(e.getMessage()).append('\n');
                continue;
            }
            out.append(" hardness=").append(state.getDestroySpeed(EmptyBlockGetter.INSTANCE, pos));
            out.append(" needs_tool=").append(state.requiresCorrectToolForDrops());
            out.append(" friction=").append(state.getBlock().getFriction());
            out.append(" speed=").append(state.getBlock().getSpeedFactor());
            out.append(" jump=").append(state.getBlock().getJumpFactor());
            out.append(" collision=");
            boxes(out, state.getCollisionShape(EmptyBlockGetter.INSTANCE, pos));
            out.append(" outline=");
            boxes(out, state.getShape(EmptyBlockGetter.INSTANCE, pos));
            out.append('\n');
        }
        Files.writeString(output, out.toString(), StandardCharsets.UTF_8);
    }

    private static void boxes(final StringBuilder out, final VoxelShape shape) {
        String separator = "";
        for (AABB box : shape.toAabbs()) {
            out.append(separator).append(String.format(
                "%s,%s,%s,%s,%s,%s",
                px(box.minX), px(box.minY), px(box.minZ), px(box.maxX), px(box.maxY), px(box.maxZ)
            ));
            separator = ";";
        }
        if (separator.isEmpty()) {
            out.append("none");
        }
    }

    private static String px(final double value) {
        double pixels = value * 16.0;
        return pixels == Math.rint(pixels) ? Long.toString((long) pixels) : Double.toString(pixels);
    }
}
