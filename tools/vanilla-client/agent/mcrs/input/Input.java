package mcrs.input;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.List;
import java.util.Set;

import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.Options;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.components.DebugScreenOverlay;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.InBedChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleEngine;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.chat.Component;
import net.minecraft.world.inventory.ContainerInput;

public final class Input {

    private static final boolean MINIMIZE = Boolean.getBoolean("mcrs.minimize");
    private static final Field TITLE;
    private static final Field HUD;
    private static final Method GUI_SCREEN;
    private static final Method MINIMIZE_SDL;
    private static final Method MINIMIZE_GLFW;
    private static final Field GRABBED;

    static {
        try {
            Class<?> holder = hasClass("net.minecraft.client.gui.Hud")
                    ? Class.forName("net.minecraft.client.gui.Hud") : Gui.class;
            HUD = holder == Gui.class ? null : Gui.class.getField("hud");
            TITLE = holder.getDeclaredField("title");
            TITLE.setAccessible(true);
            GUI_SCREEN = Arrays.stream(Gui.class.getMethods())
                    .filter(method -> method.getName().equals("screen") && method.getParameterCount() == 0)
                    .findFirst().orElse(null);
            GRABBED = MouseHandler.class.getDeclaredField("mouseGrabbed");
            GRABBED.setAccessible(true);
            MINIMIZE_SDL = hasClass("org.lwjgl.sdl.SDLVideo")
                    ? Class.forName("org.lwjgl.sdl.SDLVideo").getMethod("SDL_MinimizeWindow", long.class) : null;
            MINIMIZE_GLFW = hasClass("org.lwjgl.glfw.GLFW")
                    ? Class.forName("org.lwjgl.glfw.GLFW").getMethod("glfwIconifyWindow", long.class) : null;
        } catch (ReflectiveOperationException exception) {
            throw new IllegalStateException(exception);
        }
    }

    private static boolean hasClass(String name) {
        try {
            Class.forName(name, false, Input.class.getClassLoader());
            return true;
        } catch (ClassNotFoundException exception) {
            return false;
        }
    }

    private static Screen screen(Minecraft client) throws ReflectiveOperationException {
        return (Screen) (GUI_SCREEN != null ? GUI_SCREEN.invoke(client.gui) : Minecraft.class.getField("screen").get(client));
    }

    private static boolean minimize(Minecraft client) throws ReflectiveOperationException {
        long handle = client.getWindow().handle();
        if (MINIMIZE_SDL != null) {
            return (boolean) MINIMIZE_SDL.invoke(null, handle);
        }
        if (MINIMIZE_GLFW != null) {
            MINIMIZE_GLFW.invoke(null, handle);
        }
        return true;
    }

    private static Object seen;
    private static boolean minimized;
    private static int tick;
    private static boolean started;
    private static boolean attacking;
    private static int auto = Integer.MIN_VALUE;
    private static int waited;
    private static List<String[]> lines = List.of();
    private static List<String[]> chats = List.of();
    private static List<String[]> types = List.of();

    private Input() {}

    public static void tick() throws ReflectiveOperationException {
        Minecraft client = Minecraft.getInstance();
        if (MINIMIZE && !minimized) {
            minimized = minimize(client);
        }
        if (!started && client.player != null) {
            List<String> script = auto == Integer.MIN_VALUE ? readScript() : List.of();
            if (!script.isEmpty()) {
                String[] first = script.getFirst().split(" +");
                auto = first[0].equals("auto") ? Integer.parseInt(first[1]) : -1;
            }
            if (auto >= 0 && ++waited >= auto) {
                start();
            }
        }
        Object shown = TITLE.get(HUD == null ? client.gui : HUD.get(client.gui));
        if (shown != seen) {
            seen = shown;
            String text = shown instanceof Component component ? component.getString() : "";
            if (text.equals("Go")) {
                start();
            } else if (text.equals("Stop")) {
                lines = List.of();
                chats = List.of();
                types = List.of();
            }
        }
        tick++;
        String keys = "none";
        Set<String> pressed = Set.of();
        LocalPlayer player = client.player;
        for (String[] line : lines) {
            int at = Integer.parseInt(line[0]);
            if (at > tick) {
                break;
            }
            keys = line[1];
            pressed = at == tick ? Set.of(keys.split(",")) : Set.of();
            if (at == tick && line.length == 4 && player != null) {
                player.setYRot(Float.parseFloat(line[2]));
                player.setXRot(Float.parseFloat(line[3]));
            }
        }
        Set<String> held = Set.of(keys.split(","));
        boolean attack = held.contains("attack");
        if (attack && !attacking) {
            KeyMapping.click(client.options.keyAttack.getDefaultKey());
        }
        attacking = attack;
        GRABBED.setBoolean(client.mouseHandler, attack && screen(client) == null);
        hold(client.options, held);
        chat(player);
        type(client);
        if (held.contains("particles")) {
            particles(client);
        }
        if (pressed.contains("leave_bed") && screen(client) instanceof InBedChatScreen bed) {
            bed.onClose();
        }
        press(client, pressed);
    }

    private static List<String> readScript() {
        try {
            return Files.readAllLines(Agent.script);
        } catch (IOException exception) {
            throw new UncheckedIOException(exception);
        }
    }

    private static void start() {
        List<String> text = readScript();
        started = true;
        String first = text.getFirst();
        tick = first.startsWith("go ") ? Integer.parseInt(first.substring("go ".length())) : -1;
        List<String> body = text.stream().skip(1).filter(line -> !line.isBlank())
                .map(String::trim).toList();
        lines = body.stream().filter(line -> !line.startsWith("chat ") && !line.startsWith("type "))
                .map(line -> line.split(" +")).toList();
        chats = body.stream().filter(line -> line.startsWith("chat "))
                .map(line -> line.split(" +", 3)).toList();
        types = body.stream().filter(line -> line.startsWith("type "))
                .map(line -> line.split(" +", 3)).toList();
        System.out.println("input: Go at step tick " + (tick + 1) + ", " + lines.size() + " lines: "
                + lines.stream().map(Arrays::toString).toList() + ", " + chats.size() + " chats, " + types.size() + " types");
    }

    private static void chat(LocalPlayer player) {
        for (String[] chat : chats) {
            if (player == null || Integer.parseInt(chat[1]) != tick) {
                continue;
            }
            if (chat[2].startsWith("/")) {
                player.connection.sendCommand(chat[2].substring(1));
            } else {
                player.connection.sendChat(chat[2]);
            }
            System.out.println("input: chat " + chat[2] + " at step tick " + tick);
        }
    }

    private static void type(Minecraft client) throws ReflectiveOperationException {
        for (String[] type : types) {
            if (Integer.parseInt(type[1]) != tick) {
                continue;
            }
            Screen screen = screen(client);
            if (screen == null) {
                System.out.println("input: no screen for type " + type[2]);
                continue;
            }
            type[2].codePoints().forEach(codepoint -> screen.charTyped(new CharacterEvent(codepoint)));
            String value = screen.getFocused() instanceof EditBox box ? box.getValue() : "<no field>";
            System.out.println("input: type " + type[2] + " into " + screen.getClass().getSimpleName()
                    + ", field now " + value + ", at step tick " + tick);
        }
    }

    private static void particles(Minecraft client) throws ReflectiveOperationException {
        ParticleEngine engine = client.particleEngine;
        for (Field field : ParticleEngine.class.getDeclaredFields()) {
            field.setAccessible(true);
            Object value = field.get(engine);
            if (value instanceof java.util.Queue<?> queue && field.getName().equals("particlesToAdd")) {
                for (Object particle : queue) {
                    logParticle(particle, "new");
                }
            } else if (value instanceof java.util.Map<?, ?> map && field.getName().equals("particles")) {
                for (Object group : map.values()) {
                    for (Field inner : group.getClass().getSuperclass().getDeclaredFields()) {
                        inner.setAccessible(true);
                        if (inner.get(group) instanceof Iterable<?> iterable) {
                            for (Object particle : iterable) {
                                logParticle(particle, "live");
                            }
                        }
                    }
                }
            }
        }
    }

    private static void logParticle(Object particle, String state) throws ReflectiveOperationException {
        String[] names = {"x", "y", "z", "xd", "yd", "zd", "age"};
        StringBuilder line = new StringBuilder("input: particle " + state + " tick " + tick + " "
                + particle.getClass().getSimpleName());
        for (String name : names) {
            Field field = Particle.class.getDeclaredField(name);
            field.setAccessible(true);
            line.append(' ').append(name).append('=').append(field.get(particle));
        }
        System.out.println(line);
    }

    private static void press(Minecraft client, Set<String> pressed) throws ReflectiveOperationException {
        String[] names = {"drop", "swap_hands", "inventory", "perspective", "pick", "open_chat"};
        String[] mappings = {"key.drop", "key.swapOffhand", "key.inventory", "key.togglePerspective", "key.pickItem",
                "key.chat"};
        for (int index = 0; index < names.length; index++) {
            if (pressed.contains(names[index])) {
                KeyMapping.click(KeyMapping.get(mappings[index]).getDefaultKey());
                System.out.println("input: " + names[index] + " at step tick " + tick);
            }
        }
        if (pressed.contains("debug")) {
            client.debugEntries.toggleDebugOverlay();
        }
        DebugScreenOverlay overlay = client.getDebugOverlay();
        if (pressed.contains("debug_fps")) {
            overlay.toggleFpsCharts();
        }
        if (pressed.contains("debug_network")) {
            overlay.toggleNetworkCharts();
        }
        if (pressed.contains("debug_profiler")) {
            overlay.toggleProfilerChart();
        }
        if (pressed.stream().anyMatch(key -> key.startsWith("debug"))) {
            System.out.println("input: debug overlay " + client.debugEntries.isOverlayVisible() + " fps charts "
                    + overlay.showFpsCharts() + " network charts " + overlay.showNetworkCharts()
                    + " profiler chart " + overlay.showProfilerChart() + " at step tick " + tick);
        }
        if (pressed.contains("close") && screen(client) != null) {
            screen(client).onClose();
        }
        if (pressed.contains("leave")) {
            if (client.level != null) {
                client.level.disconnect(ClientLevel.DEFAULT_QUIT_MESSAGE);
            }
            for (java.lang.reflect.Method method : Minecraft.class.getDeclaredMethods()) {
                if (method.getName().equals("disconnectWithProgressScreen") && method.getParameterCount() == 0) {
                    method.setAccessible(true);
                    try {
                        method.invoke(client);
                    } catch (ReflectiveOperationException exception) {
                        throw new IllegalStateException(exception);
                    }
                    System.out.println("input: leave at step tick " + tick);
                }
            }
        }
        LocalPlayer player = client.player;
        for (String key : pressed) {
            if (!key.startsWith("click:") || player == null) {
                continue;
            }
            if (!(screen(client) instanceof AbstractContainerScreen<?>)) {
                System.out.println("input: no container screen for " + key);
                continue;
            }
            int slot = Integer.parseInt(key.substring("click:".length()));
            client.gameMode.handleContainerInput(player.containerMenu.containerId, slot, 0,
                    ContainerInput.PICKUP, player);
            System.out.println("input: primary click on slot " + slot + " at step tick " + tick);
        }
    }

    private static void hold(Options options, Set<String> keys) {
        KeyMapping[] mappings = {options.keyUp, options.keyDown, options.keyLeft, options.keyRight,
                options.keyJump, options.keyShift, options.keySprint, options.keyUse, options.keyAttack};
        String[] names = {"forward", "backward", "left", "right", "jump", "shift", "sprint", "use", "attack"};
        for (int index = 0; index < names.length; index++) {
            mappings[index].setDown(keys.contains(names[index]));
        }
    }
}
