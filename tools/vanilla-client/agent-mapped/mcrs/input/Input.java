package mcrs.input;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.util.List;
import java.util.Set;

public final class Input {
    private static final String MINECRAFT = "net.minecraft.client.Minecraft";
    private static final String OPTIONS = "net.minecraft.client.Options";
    private static final String KEY_MAPPING = "net.minecraft.client.KeyMapping";
    private static final String GAME_MODE = "net.minecraft.client.multiplayer.MultiPlayerGameMode";
    private static final String CLIENT_LEVEL = "net.minecraft.client.multiplayer.ClientLevel";
    private static final String COMPONENT = "net.minecraft.network.chat.Component";
    private static final String PLAYER = "net.minecraft.world.entity.player.Player";
    private static final String CLICK_TYPE = "net.minecraft.world.inventory.ClickType";
    private static final String PLAYER_LOCAL = "net.minecraft.client.player.LocalPlayer";
    private static final String LISTENER = "net.minecraft.client.multiplayer.ClientPacketListener";
    private static final String KEY = "com.mojang.blaze3d.platform.InputConstants$Key";
    private static final String[] KEY_NAMES = {"forward", "backward", "left", "right", "jump",
            "shift", "sprint", "use", "attack"};
    private static final String[] KEY_FIELDS = {"keyUp", "keyDown", "keyLeft", "keyRight",
            "keyJump", "keyShift", "keySprint", "keyUse", "keyAttack"};

    private static int delay = -1;
    private static int waited;
    private static int tick = Integer.MIN_VALUE;
    private static List<String[]> lines = List.of();
    private static List<String[]> chats = List.of();

    private Input() {}

    public static void tick() throws ReflectiveOperationException, IOException {
        Names names = Agent.names;
        Object client = names.method(MINECRAFT, "getInstance").invoke(null);
        Object player = names.field(MINECRAFT, "player").get(client);
        if (tick == Integer.MIN_VALUE) {
            if (delay < 0) {
                configure();
            }
            if (player != null && ++waited >= delay) {
                start();
            }
            return;
        }
        tick++;
        String keys = "none";
        Set<String> pressed = Set.of();
        for (String[] line : lines) {
            int at = Integer.parseInt(line[0]);
            if (at > tick) {
                break;
            }
            keys = line[1];
            pressed = at == tick ? Set.of(keys.split(",")) : Set.of();
            if (at == tick && line.length == 4 && player != null) {
                Method yaw = names.method("net.minecraft.world.entity.Entity", "setYRot", "float");
                Method pitch = names.method("net.minecraft.world.entity.Entity", "setXRot", "float");
                yaw.invoke(player, Float.parseFloat(line[2]));
                pitch.invoke(player, Float.parseFloat(line[3]));
            }
        }
        Object options = names.field(MINECRAFT, "options").get(client);
        Set<String> held = Set.of(keys.split(","));
        for (int index = 0; index < KEY_NAMES.length; index++) {
            Object mapping = names.field(OPTIONS, KEY_FIELDS[index]).get(options);
            names.method(KEY_MAPPING, "setDown", "boolean").invoke(mapping,
                    held.contains(KEY_NAMES[index]));
        }
        press(names, client, player, pressed);
        chat(names, player);
    }

    private static void chat(Names names, Object player) throws ReflectiveOperationException {
        for (String[] chat : chats) {
            if (player == null || Integer.parseInt(chat[1]) != tick) {
                continue;
            }
            Object connection = names.field(PLAYER_LOCAL, "connection").get(player);
            if (chat[2].startsWith("/")) {
                names.method(LISTENER, "sendCommand", "java.lang.String").invoke(connection,
                        chat[2].substring(1));
            } else {
                names.method(LISTENER, "sendChat", "java.lang.String").invoke(connection, chat[2]);
            }
            System.out.println("input: chat " + chat[2] + " at step tick " + tick);
        }
    }

    private static void start() {
        List<String> text;
        try {
            text = Files.readAllLines(Agent.script);
        } catch (IOException exception) {
            throw new UncheckedIOException(exception);
        }
        List<String> body = text.stream().skip(1).filter(line -> !line.isBlank())
                .map(String::trim).toList();
        lines = body.stream().filter(line -> !line.startsWith("chat ") && !line.startsWith("type "))
                .map(line -> line.split(" +")).toList();
        chats = body.stream().filter(line -> line.startsWith("chat "))
                .map(line -> line.split(" +", 3)).toList();
        tick = -1;
        System.out.println("input: start, " + lines.size() + " lines");
    }

    static void configure() throws IOException {
        delay = Integer.parseInt(Files.readAllLines(Agent.script).getFirst().split(" +")[1]);
    }

    private static void press(Names names, Object client, Object player, Set<String> pressed)
            throws ReflectiveOperationException {
        String[] pressNames = {"inventory", "pick"};
        String[] pressMappings = {"key.inventory", "key.pickItem"};
        for (int index = 0; index < pressNames.length; index++) {
            if (pressed.contains(pressNames[index])) {
                Object mapping = names.method(KEY_MAPPING, "get", "java.lang.String").invoke(null,
                        pressMappings[index]);
                Object key = names.method(KEY_MAPPING, "getDefaultKey").invoke(mapping);
                names.method(KEY_MAPPING, "click", KEY).invoke(null, key);
                System.out.println("input: " + pressNames[index] + " at step tick " + tick);
            }
        }
        Field screenField = names.field(MINECRAFT, "screen");
        Object screen = screenField.get(client);
        if (pressed.contains("close") && screen != null) {
            names.method("net.minecraft.client.gui.screens.Screen", "onClose").invoke(screen);
        }
        if (pressed.contains("leave")) {
            Object level = names.field(MINECRAFT, "level").get(client);
            if (level != null) {
                try {
                    names.method(CLIENT_LEVEL, "disconnect").invoke(level);
                } catch (NoSuchMethodException missing) {
                    names.method(CLIENT_LEVEL, "disconnect", COMPONENT).invoke(level,
                            names.field(CLIENT_LEVEL, "DEFAULT_QUIT_MESSAGE").get(null));
                }
            }
            Method disconnect;
            try {
                disconnect = names.method(MINECRAFT, "disconnect");
            } catch (NoSuchMethodException missing) {
                disconnect = names.method(MINECRAFT, "disconnectWithProgressScreen");
            }
            disconnect.invoke(client);
            System.out.println("input: leave at step tick " + tick);
        }
        for (String key : pressed) {
            if (!key.startsWith("click:") || player == null) {
                continue;
            }
            int slot = Integer.parseInt(key.substring("click:".length()));
            Object menu = names.field(PLAYER, "containerMenu").get(player);
            Object id = names.field("net.minecraft.world.inventory.AbstractContainerMenu",
                    "containerId").get(menu);
            Object pickup = names.field(CLICK_TYPE, "PICKUP").get(null);
            Object mode = names.field(MINECRAFT, "gameMode").get(client);
            names.method(GAME_MODE, "handleInventoryMouseClick", "int", "int", "int", CLICK_TYPE,
                    PLAYER).invoke(mode, id, slot, 0, pickup, player);
            System.out.println("input: primary click on slot " + slot + " at step tick " + tick);
        }
    }
}
