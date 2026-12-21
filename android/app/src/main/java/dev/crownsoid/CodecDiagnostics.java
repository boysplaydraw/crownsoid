package dev.crownsoid;

import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.os.Build;
import java.util.*;

final class CodecDiagnostics {
    static final class CodecInfo {
        final String label, mime, decoderName, statusText;
        final boolean available, hardware;
        CodecInfo(String label, String mime, String decoderName, boolean available, boolean hardware, String statusText) {
            this.label = label;
            this.mime = mime;
            this.decoderName = decoderName;
            this.available = available;
            this.hardware = hardware;
            this.statusText = statusText;
        }
    }

    static boolean isHardwareName(String rawName) {
        if (rawName == null || rawName.isEmpty()) return false;
        String name = rawName.toLowerCase(Locale.ROOT);
        if (name.startsWith("omx.google.") || name.startsWith("c2.android.")
                || name.contains(".sw.") || name.contains(".software.")
                || name.contains("ffmpeg") || name.contains("dav1d")) {
            return false;
        }
        return name.startsWith("omx.") || name.startsWith("c2.");
    }

    static String classifyDecoder(String name, boolean hardwareAccelerated, boolean available) {
        if (!available || name == null || name.isEmpty()) return "Desteklenmiyor";
        if (hardwareAccelerated) return "Hazır (Donanım)";
        return "Yazılım";
    }

    static List<CodecInfo> probe() {
        String[][] targets = {
            {"H.264 (AVC)", "video/avc"},
            {"H.265 (HEVC)", "video/hevc"},
            {"AV1", "video/av01"}
        };
        List<CodecInfo> out = new ArrayList<>();
        MediaCodecInfo[] all;
        try {
            all = new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos();
        } catch (RuntimeException unavailable) {
            for (String[] t : targets) {
                out.add(new CodecInfo(t[0], t[1], "", false, false, "Denetlenemedi"));
            }
            return out;
        }
        for (String[] t : targets) {
            String bestName = "";
            boolean bestHw = false;
            boolean found = false;
            for (MediaCodecInfo info : all) {
                if (info.isEncoder()) continue;
                boolean matches = false;
                for (String mime : info.getSupportedTypes()) {
                    if (t[1].equalsIgnoreCase(mime)) { matches = true; break; }
                }
                if (!matches) continue;
                boolean hw;
                if (Build.VERSION.SDK_INT >= 29) {
                    hw = info.isHardwareAccelerated();
                } else {
                    hw = isHardwareName(info.getName());
                }
                if (!found || (hw && !bestHw)) {
                    found = true;
                    bestName = info.getName();
                    bestHw = hw;
                }
            }
            out.add(new CodecInfo(t[0], t[1], bestName, found, bestHw,
                classifyDecoder(bestName, bestHw, found)));
        }
        return out;
    }

    static int hardwareCount(List<CodecInfo> list) {
        int n = 0;
        for (CodecInfo c : list) if (c.hardware) n++;
        return n;
    }

    static String formatReport(List<CodecInfo> list, boolean tv, int sdkInt, String device) {
        StringBuilder sb = new StringBuilder();
        sb.append("Crownsoid Codec Tanılama\n");
        sb.append("Cihaz: ").append(device).append(" (").append(tv ? "Android TV" : "Mobil/Tablet")
          .append(", API ").append(sdkInt).append(")\n");
        sb.append("Donanım çözücü: ").append(hardwareCount(list)).append('/').append(list.size()).append('\n');
        for (CodecInfo c : list) {
            sb.append("- ").append(c.label).append(": ").append(c.statusText);
            if (!c.decoderName.isEmpty()) sb.append(" • ").append(c.decoderName);
            sb.append('\n');
        }
        return sb.toString().trim();
    }
}
