package com.hsh.hwpviewer;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 아주 작은 JSON 파서 — 코어가 돌려주는 구조를 읽는 만큼만.
 *
 * 안드로이드 `org.json` 을 쓰면 되지만, 그러면 PC 에서 도는 단위 시험(JVM)에서 같은 코드를
 * 돌릴 수 없어 직접 만들었습니다. 객체·배열·문자열·숫자·참/거짓·없음만 다룹니다.
 */
public final class Json {
    private final String text;
    private int at;

    private Json(String text) {
        this.text = text;
    }

    public static Object parse(String source) {
        Json json = new Json(source);
        json.skip();
        Object value = json.value();
        return value;
    }

    @SuppressWarnings("unchecked")
    public static Map<String, Object> object(String source) {
        Object value = parse(source);
        if (value instanceof Map) {
            return (Map<String, Object>) value;
        }
        throw new IllegalArgumentException("JSON 객체가 아니에요");
    }

    public static String string(Map<String, Object> map, String key, String fallback) {
        Object value = map.get(key);
        return value instanceof String ? (String) value : fallback;
    }

    public static int integer(Map<String, Object> map, String key, int fallback) {
        Object value = map.get(key);
        if (value instanceof Number) {
            return ((Number) value).intValue();
        }
        return fallback;
    }

    public static boolean bool(Map<String, Object> map, String key, boolean fallback) {
        Object value = map.get(key);
        return value instanceof Boolean ? (Boolean) value : fallback;
    }

    @SuppressWarnings("unchecked")
    public static List<Object> array(Map<String, Object> map, String key) {
        Object value = map.get(key);
        if (value instanceof List) {
            return (List<Object>) value;
        }
        return new ArrayList<>();
    }

    private Object value() {
        skip();
        if (at >= text.length()) {
            throw new IllegalArgumentException("JSON 이 일찍 끝났어요");
        }
        char c = text.charAt(at);
        switch (c) {
            case '{':
                return objectValue();
            case '[':
                return arrayValue();
            case '"':
                return stringValue();
            case 't':
                expect("true");
                return Boolean.TRUE;
            case 'f':
                expect("false");
                return Boolean.FALSE;
            case 'n':
                expect("null");
                return null;
            default:
                return numberValue();
        }
    }

    private Map<String, Object> objectValue() {
        Map<String, Object> map = new HashMap<>();
        at++; // {
        skip();
        if (at < text.length() && text.charAt(at) == '}') {
            at++;
            return map;
        }
        boolean closed = false;
        while (at < text.length()) {
            skip();
            String key = stringValue();
            skip();
            if (at < text.length() && text.charAt(at) == ':') {
                at++;
            }
            map.put(key, value());
            skip();
            if (at < text.length() && text.charAt(at) == ',') {
                at++;
                continue;
            }
            if (at < text.length() && text.charAt(at) == '}') {
                at++;
                closed = true;
                break;
            }
            break;
        }
        if (!closed) {
            throw new IllegalArgumentException("JSON 객체가 닫히지 않았어요");
        }
        return map;
    }

    private List<Object> arrayValue() {
        List<Object> list = new ArrayList<>();
        at++; // [
        skip();
        if (at < text.length() && text.charAt(at) == ']') {
            at++;
            return list;
        }
        boolean closed = false;
        while (at < text.length()) {
            list.add(value());
            skip();
            if (at < text.length() && text.charAt(at) == ',') {
                at++;
                continue;
            }
            if (at < text.length() && text.charAt(at) == ']') {
                at++;
                closed = true;
                break;
            }
            break;
        }
        if (!closed) {
            throw new IllegalArgumentException("JSON 배열이 닫히지 않았어요");
        }
        return list;
    }

    private String stringValue() {
        if (at >= text.length() || text.charAt(at) != '"') {
            throw new IllegalArgumentException("JSON 문자열이 와야 해요");
        }
        at++;
        StringBuilder out = new StringBuilder();
        while (at < text.length()) {
            char c = text.charAt(at++);
            if (c == '"') {
                break;
            }
            if (c == '\\') {
                if (at >= text.length()) {
                    break;
                }
                char escape = text.charAt(at++);
                switch (escape) {
                    case 'n':
                        out.append('\n');
                        break;
                    case 't':
                        out.append('\t');
                        break;
                    case 'r':
                        out.append('\r');
                        break;
                    case 'b':
                        out.append('\b');
                        break;
                    case 'f':
                        out.append('\f');
                        break;
                    case 'u':
                        if (at + 4 <= text.length()) {
                            out.append((char) Integer.parseInt(text.substring(at, at + 4), 16));
                            at += 4;
                        }
                        break;
                    default:
                        out.append(escape);
                }
            } else {
                out.append(c);
            }
        }
        return out.toString();
    }

    private Double numberValue() {
        int start = at;
        while (at < text.length()) {
            char c = text.charAt(at);
            if (c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E' || (c >= '0' && c <= '9')) {
                at++;
            } else {
                break;
            }
        }
        if (start == at) {
            throw new IllegalArgumentException("JSON 값을 읽지 못했어요: " + text.charAt(at));
        }
        return Double.parseDouble(text.substring(start, at));
    }

    private void expect(String word) {
        if (!text.startsWith(word, at)) {
            throw new IllegalArgumentException("JSON 에 " + word + " 이(가) 없어요");
        }
        at += word.length();
    }

    private void skip() {
        while (at < text.length() && Character.isWhitespace(text.charAt(at))) {
            at++;
        }
    }
}
