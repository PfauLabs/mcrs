package mcrs.input;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.nio.file.Path;
import java.security.ProtectionDomain;
import java.util.Set;

public final class Agent {
    private static final String CLIENT = "net/minecraft/client/Minecraft";
    private static final String WINDOW = "com/mojang/blaze3d/platform/Window";
    private static final String GLFW = "org/lwjgl/glfw/GLFW";
    private static final int GLFW_FOCUSED = 0x20001;
    private static final int GLFW_VISIBLE = 0x20004;
    private static final boolean HIDDEN = Boolean.getBoolean("mcrs.hidden");

    static Path script;

    private Agent() {}

    public static void premain(String argument, Instrumentation instrumentation) {
        script = Path.of(argument);
        instrumentation.addTransformer(new Mute());
        instrumentation.addTransformer(new ClassFileTransformer() {
            @Override
            public byte[] transform(ClassLoader loader, String name, Class<?> redefined,
                    ProtectionDomain domain, byte[] bytes) {
                boolean window = HIDDEN && WINDOW.equals(name);
                boolean glfw = HIDDEN && GLFW.equals(name);
                if (!CLIENT.equals(name) && !window && !glfw) {
                    return null;
                }
                try {
                    if (glfw) {
                        return createHidden(bytes);
                    }
                    return window ? neverShow(bytes) : hook(bytes);
                } catch (RuntimeException exception) {
                    exception.printStackTrace();
                    throw exception;
                }
            }
        });
    }

    private static byte[] neverShow(byte[] bytes) {
        return Mute.rewrite(WINDOW, bytes, Set.of(), Set.of("show()V"), signature -> Mute.returnAtOnce(false));
    }

    private static byte[] createHidden(byte[] bytes) {
        CodeTransform hints = new CodeTransform() {
            @Override
            public void atStart(CodeBuilder builder) {
                for (int hint : new int[] {GLFW_VISIBLE, GLFW_FOCUSED}) {
                    builder.loadConstant(hint).loadConstant(0).invokestatic(
                            ClassDesc.ofInternalName(GLFW), "glfwWindowHint",
                            MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_int, ConstantDescs.CD_int));
                }
            }

            @Override
            public void accept(CodeBuilder builder, CodeElement element) {
                builder.with(element);
            }
        };
        return Mute.rewrite(GLFW, bytes, Set.of("nglfwCreateWindow(IIJJJ)J"), Set.of(), signature -> hints);
    }

    private static byte[] hook(byte[] bytes) {
        ClassFile file = ClassFile.of();
        CodeTransform call = new CodeTransform() {
            @Override
            public void atStart(CodeBuilder builder) {
                builder.invokestatic(ClassDesc.of("mcrs.input.Input"), "tick",
                        MethodTypeDesc.of(ConstantDescs.CD_void));
            }

            @Override
            public void accept(CodeBuilder builder, CodeElement element) {
                builder.with(element);
            }
        };
        return file.transformClass(file.parse(bytes), ClassTransform.transformingMethodBodies(
                method -> method.methodName().equalsString("tick")
                        && method.methodType().equalsString("()V"),
                call));
    }
}
