package dev.crownsoid;

import java.text.SimpleDateFormat;
import java.util.*;

final class SessionLog {
    private static final int MAX_ENTRIES = 150;
    private static final Deque<String> ENTRIES = new ArrayDeque<>(MAX_ENTRIES);
    private static final SimpleDateFormat FMT = new SimpleDateFormat("HH:mm:ss", Locale.US);

    static String sanitize(String raw) {
        if (raw == null) return "";
        String s = raw;
        s = s.replaceAll("(?i)Bearer\\s+[A-Za-z0-9._~+/=-]+", "Bearer [GİZLİ]");
        s = s.replaceAll("(?i)(token|signature|sig|sessionId|session_id|sid|auth-code|credential|password)=([^&\\s,;\"']+)", "$1=[GİZLİ]");
        if (s.length() > 260) s = s.substring(0, 260) + "…";
        return s.replace('\n', ' ').replace('\r', ' ');
    }

    static synchronized void add(String tag, String message) {
        String time = FMT.format(new Date());
        String line = "[" + time + "] [" + tag + "] " + sanitize(message);
        if (ENTRIES.size() >= MAX_ENTRIES) ENTRIES.removeFirst();
        ENTRIES.addLast(line);
    }

    static synchronized int count() {
        return ENTRIES.size();
    }

    static synchronized String dump() {
        if (ENTRIES.isEmpty()) return "Henüz kayıtlı oturum günlüğü yok.";
        StringBuilder sb = new StringBuilder();
        for (String line : ENTRIES) sb.append(line).append('\n');
        return sb.toString().trim();
    }

    static synchronized void clear() {
        ENTRIES.clear();
    }
}
