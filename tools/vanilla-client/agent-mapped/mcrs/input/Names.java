package mcrs.input;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

final class Names {
    private final Map<String, String> classes = new HashMap<>();
    private final Map<String, String> fields = new HashMap<>();
    private final Map<String, String> methods = new HashMap<>();

    Names(Path file) {
        try {
            String named = null;
            for (String line : Files.readAllLines(file)) {
                if (line.isEmpty() || line.startsWith("#")) {
                    continue;
                }
                String[] sides = line.strip().split(" -> ");
                if (!line.startsWith(" ")) {
                    named = sides[0];
                    classes.put(named, sides[1].substring(0, sides[1].length() - 1));
                    continue;
                }
                String left = sides[0].replaceFirst("^\\d+:\\d+:", "");
                String signature = left.substring(left.indexOf(' ') + 1);
                int open = signature.indexOf('(');
                if (open < 0) {
                    fields.put(named + "#" + signature, sides[1]);
                } else {
                    methods.put(named + "#" + signature.substring(0, signature.length() - 1),
                            sides[1]);
                }
            }
        } catch (IOException exception) {
            throw new UncheckedIOException(exception);
        }
    }

    String internal(String named) {
        return classes.get(named);
    }

    String obfuscatedMethod(String named, String name, String... parameters) {
        return methods.get(named + "#" + name + "(" + String.join(",", parameters));
    }

    Class<?> type(String named) throws ClassNotFoundException {
        return Class.forName(classes.getOrDefault(named, named));
    }

    Field field(String named, String name) throws ReflectiveOperationException {
        Field field = type(named).getDeclaredField(fields.get(named + "#" + name));
        field.setAccessible(true);
        return field;
    }

    Method method(String named, String name, String... parameters)
            throws ReflectiveOperationException {
        Class<?>[] types = Arrays.stream(parameters).map(parameter -> {
            try {
                return switch (parameter) {
                    case "int" -> int.class;
                    case "boolean" -> boolean.class;
                    case "float" -> float.class;
                    case "java.lang.String" -> String.class;
                    default -> type(parameter);
                };
            } catch (ClassNotFoundException exception) {
                throw new IllegalStateException(exception);
            }
        }).toArray(Class<?>[]::new);
        String key = named + "#" + name + "(" + String.join(",", parameters);
        String obfuscated = methods.get(key);
        if (obfuscated == null) {
            throw new NoSuchMethodException(key);
        }
        Method method = type(named).getDeclaredMethod(obfuscated, types);
        method.setAccessible(true);
        return method;
    }
}
