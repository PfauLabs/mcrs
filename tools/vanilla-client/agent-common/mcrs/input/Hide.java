package mcrs.input;

import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;

final class Hide implements ClassFileTransformer {
    private static final long SDL_FULLSCREEN = 0x1L;
    private static final long SDL_HIDDEN = 0x8L;
    private static final long SDL_NOT_FOCUSABLE = 0x80000000L;
    private static final int GLFW_FOCUSED = 0x20001;
    private static final int GLFW_VISIBLE = 0x20004;

    private static final Map<String, Set<String>> REQUIRED = Map.of(
            "org/lwjgl/sdl/SDLVideo", Set.of(
                    "nSDL_CreateWindow(JIIJ)J",
                    "SDL_CreatePopupWindow(JIIIIJ)J",
                    "SDL_CreateWindowWithProperties(I)J",
                    "SDL_ShowWindow(J)Z",
                    "SDL_RaiseWindow(J)Z",
                    "SDL_MaximizeWindow(J)Z",
                    "SDL_RestoreWindow(J)Z",
                    "SDL_SetWindowFullscreen(JZ)Z",
                    "SDL_ShowWindowSystemMenu(JII)Z",
                    "SDL_FlashWindow(JI)Z"),
            "org/lwjgl/sdl/SDLRender", Set.of("nSDL_CreateWindowAndRenderer(JIIJJJ)Z"),
            "org/lwjgl/sdl/SDLMessageBox", Set.of(
                    "nSDL_ShowMessageBox(JJ)Z",
                    "nSDL_ShowSimpleMessageBox(IJJJ)Z"),
            "org/lwjgl/glfw/GLFW", Set.of(
                    "nglfwCreateWindow(IIJJJ)J",
                    "glfwShowWindow(J)V",
                    "glfwFocusWindow(J)V",
                    "glfwRestoreWindow(J)V",
                    "glfwMaximizeWindow(J)V",
                    "glfwRequestWindowAttention(J)V",
                    "glfwSetWindowMonitor(JJIIIII)V"));

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined,
            ProtectionDomain domain, byte[] bytes) {
        Set<String> required = name == null ? null : REQUIRED.get(name);
        return required == null ? null : Mute.rewrite(name, bytes, required, Set.of(), Hide::hidden);
    }

    private static CodeTransform hidden(String signature) {
        return switch (signature) {
            case "nSDL_CreateWindow(JIIJ)J", "nSDL_CreateWindowAndRenderer(JIIJJJ)Z" -> first(sdlFlags(4));
            case "SDL_CreatePopupWindow(JIIIIJ)J" -> first(sdlFlags(6));
            case "SDL_CreateWindowWithProperties(I)J" -> first(sdlProperties());
            case "nglfwCreateWindow(IIJJJ)J" -> first(glfwWindow());
            default -> Mute.returnAtOnce(signature.endsWith("Z"));
        };
    }

    private static CodeTransform first(Consumer<CodeBuilder> head) {
        return new CodeTransform() {
            @Override
            public void atStart(CodeBuilder builder) {
                head.accept(builder);
            }

            @Override
            public void accept(CodeBuilder builder, CodeElement element) {
                builder.with(element);
            }
        };
    }

    private static Consumer<CodeBuilder> sdlFlags(int slot) {
        return builder -> builder.lload(slot)
                .loadConstant(~SDL_FULLSCREEN).land()
                .loadConstant(SDL_HIDDEN | SDL_NOT_FOCUSABLE).lor()
                .lstore(slot);
    }

    private static Consumer<CodeBuilder> sdlProperties() {
        ClassDesc properties = ClassDesc.of("org.lwjgl.sdl.SDLProperties");
        MethodTypeDesc set = MethodTypeDesc.of(ConstantDescs.CD_boolean, ConstantDescs.CD_int,
                ClassDesc.of("java.lang.CharSequence"), ConstantDescs.CD_boolean);
        Map<String, Integer> values = Map.of("hidden", 1, "focusable", 0, "fullscreen", 0);
        return builder -> values.forEach((key, value) -> builder.iload(0)
                .loadConstant("SDL.window.create." + key)
                .loadConstant(value)
                .invokestatic(properties, "SDL_SetBooleanProperty", set)
                .pop());
    }

    private static Consumer<CodeBuilder> glfwWindow() {
        ClassDesc glfw = ClassDesc.of("org.lwjgl.glfw.GLFW");
        MethodTypeDesc hint = MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_int, ConstantDescs.CD_int);
        return builder -> builder
                .loadConstant(GLFW_VISIBLE).loadConstant(0).invokestatic(glfw, "glfwWindowHint", hint)
                .loadConstant(GLFW_FOCUSED).loadConstant(0).invokestatic(glfw, "glfwWindowHint", hint)
                .lconst_0().lstore(4);
    }
}
