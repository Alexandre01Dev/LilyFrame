package lilyframe;

import java.lang.reflect.AccessibleObject;
import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.RecordComponent;
import java.lang.reflect.Type;
import java.lang.reflect.WildcardType;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * JSON, which is what a page and its program say to each other. An object is a record or a {@link Map}, an array a
 * {@link List} or an array, an enum its constant's name; read without a type, a number is a {@link Long} when it is whole and
 * a {@link Double} when it is not.
 */
public final class Json {
    private static final int DEEPEST = 256;

    private Json() {}

    // ---- Writing. ----

    /** The JSON of a record, a map, an iterable, an array, an enum, a text, a number, a boolean or null. */
    public static String write(Object value) {
        StringBuilder out = new StringBuilder();
        write(value, out);
        return out.toString();
    }

    private static void write(Object value, StringBuilder out) {
        switch (value) {
            case null -> out.append("null");
            case CharSequence text -> quote(text, out);
            case Character c -> quote(c.toString(), out);
            case Boolean b -> out.append(b);
            case Number n -> {
                if (!Double.isFinite(n.doubleValue()) && (n instanceof Double || n instanceof Float)) {
                    throw new IllegalArgumentException(n + " has no JSON");
                }
                out.append(n);
            }
            case Enum<?> constant -> quote(constant.name(), out);
            case Record r -> {
                Map<String, Object> members = new LinkedHashMap<>();
                for (RecordComponent c : r.getClass().getRecordComponents()) members.put(c.getName(), of(r, c));
                write(members, out);
            }
            case Map<?, ?> map -> {
                String before = "{";
                for (Map.Entry<?, ?> member : map.entrySet()) {
                    quote(String.valueOf(member.getKey()), out.append(before));
                    write(member.getValue(), out.append(':'));
                    before = ",";
                }
                out.append(map.isEmpty() ? "{}" : "}");
            }
            case Iterable<?> items -> {
                String before = "";
                out.append('[');
                for (Object item : items) {
                    write(item, out.append(before));
                    before = ",";
                }
                out.append(']');
            }
            case Object array when array.getClass().isArray() -> {
                out.append('[');
                for (int i = 0; i < Array.getLength(array); i++) write(Array.get(array, i), i == 0 ? out : out.append(','));
                out.append(']');
            }
            default -> throw new IllegalArgumentException(value.getClass().getName()
                + " has no JSON: a page takes records, maps, lists, arrays, enums, texts, numbers and booleans");
        }
    }

    private static Object of(Record r, RecordComponent c) {
        reach(c.getAccessor());
        try {
            return c.getAccessor().invoke(r);
        } catch (ReflectiveOperationException e) {
            throw unreadable(r.getClass(), e);
        }
    }

    private static void quote(CharSequence text, StringBuilder out) {
        out.append('"');
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == '"' || c == '\\') out.append('\\').append(c);
            else if (c < ' ') out.append(String.format("\\u%04x", (int) c));
            else out.append(c);
        }
        out.append('"');
    }

    // ---- Reading. ----

    /** Without a type: null, Boolean, Long, Double, String, {@code List<Object>} or {@code Map<String, Object>}. */
    public static Object parse(String text) {
        Parser parser = new Parser(text);
        Object value = parser.value(0);
        if (parser.next() != Parser.END) throw parser.wrong();
        return value;
    }

    /** As a record, an enum, an array of them, a text, a number (exactly, or an error), a boolean, or {@code Object}. */
    @SuppressWarnings("unchecked")
    public static <T> T read(String text, Class<T> type) {
        return (T) to(parse(text), type, "the value");
    }

    /** What {@link #parse} gave, as {@code type}; {@code at} is what an error calls it. */
    static Object to(Object value, Type type, String at) {
        if (type instanceof WildcardType wildcard) return to(value, wildcard.getUpperBounds()[0], at);
        if (type instanceof ParameterizedType generic) {
            Type of = generic.getActualTypeArguments()[generic.getActualTypeArguments().length - 1];
            if (value instanceof List<?> items && generic.getRawType() instanceof Class<?> c && c.isAssignableFrom(List.class)) {
                List<Object> made = new ArrayList<>(items.size());
                for (Object item : items) made.add(to(item, of, at + "[" + made.size() + "]"));
                return made;
            }
            if (value instanceof Map<?, ?> members && generic.getRawType() == Map.class) {
                Map<Object, Object> made = new LinkedHashMap<>();
                members.forEach((name, member) -> made.put(name, to(member, of, at + "." + name)));
                return made;
            }
            return to(value, generic.getRawType(), at);
        }
        if (!(type instanceof Class<?> c) || c == Object.class) return value;
        if (c == Void.class) return null;
        if (value == null) {
            if (c.isPrimitive()) throw expected(c, null, at);
            return null;
        }
        if (c.isArray() && value instanceof List<?> items) {
            Object made = Array.newInstance(c.getComponentType(), items.size());
            for (int i = 0; i < items.size(); i++) Array.set(made, i, to(items.get(i), c.getComponentType(), at + "[" + i + "]"));
            return made;
        }
        if (c.isRecord() && value instanceof Map<?, ?> members) return record(members, c, at);
        if (c.isEnum()) {
            return Arrays.stream(c.getEnumConstants()).filter(constant -> ((Enum<?>) constant).name().equals(value)).findFirst()
                .orElseThrow(() -> new IllegalArgumentException(at + " is " + shown(value) + ", which is none of "
                    + Arrays.toString(c.getEnumConstants())));
        }
        if (c == double.class || c == Double.class) {
            if (value instanceof Number n) return n.doubleValue();
        } else if (c == float.class || c == Float.class) {
            if (value instanceof Number n) return n.floatValue();
        } else if (c == long.class || c == Long.class) {
            if (value instanceof Number n && whole(n)) return n.longValue();
        } else if (c == int.class || c == Integer.class) {
            if (value instanceof Number n && whole(n) && n.intValue() == n.longValue()) return n.intValue();
        } else if (c == boolean.class && value instanceof Boolean || c.isInstance(value)) {
            return value;
        }
        throw expected(c, value, at);
    }

    private static boolean whole(Number n) {
        return n instanceof Long || n.doubleValue() == Math.rint(n.doubleValue()) && Math.abs(n.doubleValue()) < 0x1p63;
    }

    private static Object record(Map<?, ?> members, Class<?> type, String at) {
        RecordComponent[] components = type.getRecordComponents();
        Object[] values = new Object[components.length];
        for (int i = 0; i < values.length; i++) {
            String name = components[i].getName();
            values[i] = to(members.get(name), components[i].getGenericType(), at + "." + name);
        }
        try {
            Constructor<?> constructor =
                type.getDeclaredConstructor(Arrays.stream(components).map(RecordComponent::getType).toArray(Class<?>[]::new));
            reach(constructor);
            return constructor.newInstance(values);
        } catch (ReflectiveOperationException e) {
            throw unreadable(type, e);
        }
    }

    /** (A record inside a class is most often not public: a program on the class path lets it be reached all the same.) */
    private static void reach(AccessibleObject member) {
        member.trySetAccessible();
    }

    private static IllegalArgumentException unreadable(Class<?> type, ReflectiveOperationException e) {
        return new IllegalArgumentException(type.getName() + " is not reached or fails: a record of a named module needs \"opens "
            + type.getPackageName() + " to lilyframe\"", e);
    }

    private static IllegalArgumentException expected(Class<?> type, Object value, String at) {
        return new IllegalArgumentException(at + ": " + type.getSimpleName() + " was expected, not " + shown(value));
    }

    private static String shown(Object value) {
        String text = write(value);
        return text.length() <= 60 ? text : text.substring(0, 60) + "...";
    }

    private static final class Parser {
        static final int END = -1;

        private final String text;
        private int at;

        Parser(String text) {
            this.text = text;
        }

        /** The next character that is not a space, left there. */
        int next() {
            while (at < text.length() && " \t\r\n".indexOf(text.charAt(at)) >= 0) at++;
            return at < text.length() ? text.charAt(at) : END;
        }

        Object value(int depth) {
            if (depth > DEEPEST) throw wrong();
            return switch (next()) {
                case '{' -> {
                    Map<String, Object> members = new LinkedHashMap<>();
                    at++;
                    while (more('}', members.isEmpty())) {
                        if (next() != '"') throw wrong();
                        String name = string();
                        take(':');
                        members.put(name, value(depth + 1));
                    }
                    yield members;
                }
                case '[' -> {
                    List<Object> items = new ArrayList<>();
                    at++;
                    while (more(']', items.isEmpty())) items.add(value(depth + 1));
                    yield items;
                }
                case '"' -> string();
                case 't' -> word("true", true);
                case 'f' -> word("false", false);
                case 'n' -> word("null", null);
                default -> number();
            };
        }

        /** Whether another item comes; else its end is passed. */
        private boolean more(char end, boolean first) {
            if (next() == end) {
                at++;
                return false;
            }
            if (!first) take(',');
            return true;
        }

        private void take(char c) {
            if (next() != c) throw wrong();
            at++;
        }

        private Object word(String word, Object value) {
            if (!text.startsWith(word, at)) throw wrong();
            at += word.length();
            return value;
        }

        private Object number() {
            int from = at;
            boolean whole = true;
            while (at < text.length() && "+-0123456789.eE".indexOf(text.charAt(at)) >= 0) whole &= ".eE".indexOf(text.charAt(at++)) < 0;
            String digits = text.substring(from, at);
            try {
                if (whole) return Long.parseLong(digits);
            } catch (NumberFormatException tooLarge) {
                // Read below, as near as a Double is.
            }
            try {
                return Double.parseDouble(digits);
            } catch (NumberFormatException e) {
                at = from;
                throw wrong();
            }
        }

        private String string() {
            StringBuilder out = new StringBuilder();
            at++;
            for (;;) {
                if (at >= text.length()) throw wrong();
                char c = text.charAt(at++);
                if (c == '"') return out.toString();
                if (c != '\\') {
                    out.append(c);
                    continue;
                }
                char escaped = at < text.length() ? text.charAt(at++) : '?';
                switch (escaped) {
                    case '"', '\\', '/' -> out.append(escaped);
                    case 'b' -> out.append('\b');
                    case 'f' -> out.append('\f');
                    case 'n' -> out.append('\n');
                    case 'r' -> out.append('\r');
                    case 't' -> out.append('\t');
                    case 'u' -> {
                        if (at + 4 > text.length()) throw wrong();
                        out.append((char) Integer.parseInt(text, at, at + 4, 16));
                        at += 4;
                    }
                    default -> throw wrong();
                }
            }
        }

        IllegalArgumentException wrong() {
            return new IllegalArgumentException("not JSON at character " + at);
        }
    }
}
