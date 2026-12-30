package mcrs.input;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeModel;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;

final class Mute implements ClassFileTransformer {
    private static final Map<String, Set<String>> REQUIRED = Map.of(
            "org/lwjgl/sdl/SDLMouse", Set.of(
                    "SDL_WarpMouseInWindow(JFF)V",
                    "SDL_WarpMouseGlobal(FF)Z",
                    "SDL_SetWindowRelativeMouseMode(JZ)Z",
                    "SDL_CaptureMouse(Z)Z"),
            "org/lwjgl/sdl/SDLVideo", Set.of(
                    "SDL_SetWindowMouseGrab(JZ)Z",
                    "SDL_SetWindowKeyboardGrab(JZ)Z"),
            "org/lwjgl/sdl/SDLKeyboard", Set.of(
                    "SDL_StartTextInput(J)Z",
                    "SDL_StartTextInputWithProperties(JI)Z",
                    "SDL_StopTextInput(J)Z",
                    "SDL_ClearComposition(J)Z",
                    "nSDL_SetTextInputArea(JJI)Z"),
            "org/lwjgl/glfw/GLFW", Set.of(
                    "glfwSetCursorPos(JDD)V",
                    "glfwSetInputMode(JII)V"));
    private static final Set<String> OPTIONAL = Set.of("glfwResetPreeditText(J)V");

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined,
            ProtectionDomain domain, byte[] bytes) {
        Set<String> required = name == null ? null : REQUIRED.get(name);
        return required == null
                ? null
                : rewrite(name, bytes, required, OPTIONAL, signature -> returnAtOnce(signature.endsWith("Z")));
    }

    static byte[] rewrite(String name, byte[] bytes, Set<String> required, Set<String> optional,
            Function<String, CodeTransform> transforms) {
        try {
            ClassFile file = ClassFile.of();
            Set<String> missing = new HashSet<>(required);
            ClassTransform transform = (builder, element) -> {
                if (element instanceof MethodModel method && method.code().isPresent()
                        && (required.contains(signature(method)) || optional.contains(signature(method)))) {
                    missing.remove(signature(method));
                    builder.transformMethod(method, (body, part) -> {
                        if (part instanceof CodeModel code) {
                            body.transformCode(code, transforms.apply(signature(method)));
                        } else {
                            body.with(part);
                        }
                    });
                } else {
                    builder.with(element);
                }
            };
            byte[] rewritten = file.transformClass(file.parse(bytes), transform);
            if (!missing.isEmpty()) {
                throw new IllegalStateException("input: " + name + " has no method " + missing);
            }
            return rewritten;
        } catch (RuntimeException exception) {
            exception.printStackTrace();
            Runtime.getRuntime().halt(9);
            return null;
        }
    }

    private static String signature(MethodModel method) {
        return method.methodName().stringValue() + method.methodType().stringValue();
    }

    static CodeTransform returnAtOnce(boolean success) {
        return new CodeTransform() {
            @Override
            public void atStart(CodeBuilder builder) {
                if (success) {
                    builder.iconst_1().ireturn();
                } else {
                    builder.return_();
                }
            }

            @Override
            public void accept(CodeBuilder builder, CodeElement element) {}
        };
    }
}
