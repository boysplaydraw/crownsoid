package dev.crownsoid;

import android.content.Context;
import java.io.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.TimeUnit;
import java.util.function.IntConsumer;
import okhttp3.*;
import org.json.*;

final class Updater {
    static final String RELEASES_API = "https://api.github.com/repos/boysplaydraw/crownsoid/releases?per_page=15";
    static final String REPO_URL = "https://github.com/boysplaydraw/crownsoid";
    private static final long MAX_JSON_BYTES = 2 * 1024 * 1024L;
    private static final long MAX_APK_BYTES = 256L * 1024L * 1024L;
    private static final OkHttpClient HTTP = new OkHttpClient.Builder()
        .followRedirects(false)
        .followSslRedirects(false)
        .retryOnConnectionFailure(false)
        .connectTimeout(12, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .callTimeout(300, TimeUnit.SECONDS)
        .build();

    static final class ReleaseInfo {
        final String tag, name, htmlUrl, assetName, downloadUrl, sha256, notes;
        final long size;
        ReleaseInfo(String tag, String name, String htmlUrl, String assetName, String downloadUrl, String sha256, long size) {
            this(tag, name, htmlUrl, assetName, downloadUrl, sha256, size, "");
        }
        ReleaseInfo(String tag, String name, String htmlUrl, String assetName, String downloadUrl, String sha256, long size, String notes) {
            this.tag = tag;
            this.name = name;
            this.htmlUrl = htmlUrl;
            this.assetName = assetName;
            this.downloadUrl = downloadUrl;
            this.sha256 = sha256;
            this.size = size;
            this.notes = notes == null ? "" : notes;
        }
    }

    static final class ReleaseNotes {
        final String tag, notes;
        ReleaseNotes(String tag, String notes) {
            this.tag = tag;
            this.notes = notes;
        }
    }

    static final class CheckResult {
        final ReleaseInfo available;
        final List<ReleaseNotes> changelog;
        CheckResult(ReleaseInfo available, List<ReleaseNotes> changelog) {
            this.available = available;
            this.changelog = changelog == null ? Collections.emptyList() : changelog;
        }
    }

    private static String stripMarkdownLinks(String s) {
        StringBuilder out = new StringBuilder(s.length());
        int pos = 0;
        while (pos < s.length()) {
            int open = s.indexOf('[', pos);
            if (open < 0) {
                out.append(s, pos, s.length());
                break;
            }
            out.append(s, pos, open);
            int mid = s.indexOf("](", open + 1);
            if (mid < 0) {
                out.append('[');
                pos = open + 1;
                continue;
            }
            int close = s.indexOf(')', mid + 2);
            if (close < 0) {
                out.append('[');
                pos = open + 1;
                continue;
            }
            out.append(s, open + 1, mid);
            pos = close + 1;
        }
        return out.toString();
    }

    static String formatReleaseNotes(String body, int maxLines) {
        if (body == null || body.isEmpty() || maxLines <= 0) return "";
        StringBuilder sb = new StringBuilder();
        boolean inFence = false;
        int count = 0;
        for (String raw : body.split("\\r?\\n")) {
            if (count >= maxLines) break;
            String t = raw.trim();
            if (t.startsWith("```")) { inFence = !inFence; continue; }
            if (inFence || t.isEmpty() || t.startsWith("<!--")) continue;
            if (t.length() >= 3 && t.matches("[-*_]+")) continue;
            boolean isHeading = false;
            while (t.startsWith("#")) { isHeading = true; t = t.substring(1).trim(); }
            if (isHeading && t.isEmpty()) continue;
            boolean bullet = false;
            for (String prefix : new String[]{"- ", "* ", "+ ", "• "}) {
                if (t.startsWith(prefix)) { t = t.substring(prefix.length()).trim(); bullet = true; break; }
            }
            t = stripMarkdownLinks(t).replace("**", "").replace("__", "").replace("`", "").trim();
            if (t.isEmpty()) continue;
            String line = (bullet || !isHeading) ? "• " + t : t;
            if (line.length() > 140) line = line.substring(0, 137) + "...";
            if (sb.length() > 0) sb.append('\n');
            sb.append(line);
            count++;
        }
        return sb.toString();
    }

    static List<ReleaseNotes> extractChangelog(JSONArray releases, int maxReleases) {
        if (releases == null || maxReleases <= 0) return Collections.emptyList();
        List<Object[]> entries = new ArrayList<>();
        for (int i = 0; i < releases.length(); i++) {
            JSONObject entry = releases.optJSONObject(i);
            if (entry == null) continue;
            if (entry.optBoolean("draft", false) || entry.optBoolean("prerelease", false)) continue;
            String tag = entry.optString("tag_name", "").trim();
            int[] ver = parseVersion(tag);
            if (ver == null) continue;
            String notes = formatReleaseNotes(entry.optString("body", ""), 8);
            if (notes.isEmpty()) continue;
            entries.add(new Object[]{ver, new ReleaseNotes(tag, notes)});
        }
        entries.sort((a, b) -> {
            int[] va = (int[]) a[0];
            int[] vb = (int[]) b[0];
            for (int k = 0; k < 4; k++) {
                if (vb[k] != va[k]) return Integer.compare(vb[k], va[k]);
            }
            return 0;
        });
        List<ReleaseNotes> out = new ArrayList<>();
        for (int i = 0; i < Math.min(maxReleases, entries.size()); i++) {
            out.add((ReleaseNotes) entries.get(i)[1]);
        }
        return out;
    }

    static int[] parseVersion(String raw) {
        if (raw == null) return null;
        String s = raw.trim();
        if (s.startsWith("v") || s.startsWith("V")) s = s.substring(1);
        int androidBuild = 0;
        int idx = s.indexOf("-android.");
        if (idx >= 0) {
            try {
                androidBuild = Integer.parseInt(s.substring(idx + 9));
            } catch (NumberFormatException e) {
                return null;
            }
            s = s.substring(0, idx);
        } else if (s.indexOf('-') >= 0) {
            return null;
        }
        String[] parts = s.split("\\.");
        if (parts.length < 2 || parts.length > 3) return null;
        try {
            int major = Integer.parseInt(parts[0]);
            int minor = Integer.parseInt(parts[1]);
            int patch = parts.length == 3 ? Integer.parseInt(parts[2]) : 0;
            if (major < 0 || minor < 0 || patch < 0 || androidBuild < 0) return null;
            return new int[]{major, minor, patch, androidBuild};
        } catch (NumberFormatException e) {
            return null;
        }
    }

    static boolean isNewer(String current, String candidate) {
        int[] c = parseVersion(current);
        int[] n = parseVersion(candidate);
        if (c == null || n == null) return false;
        for (int i = 0; i < 4; i++) {
            if (n[i] != c[i]) return n[i] > c[i];
        }
        return false;
    }

    static boolean isAllowedDownloadUrl(String url) {
        if (url == null || !url.startsWith("https://")) return false;
        for (int i = 0; i < url.length(); i++) {
            char ch = url.charAt(i);
            if (ch <= 0x20 || ch == 0x7f) return false;
        }
        String rest = url.substring(8);
        int end = rest.length();
        for (char sep : new char[]{'/', '?', '#'}) {
            int p = rest.indexOf(sep);
            if (p >= 0 && p < end) end = p;
        }
        String hostPort = rest.substring(0, end);
        if (hostPort.isEmpty() || hostPort.indexOf('@') >= 0) return false;
        int colon = hostPort.indexOf(':');
        String host = (colon >= 0 ? hostPort.substring(0, colon) : hostPort).toLowerCase(Locale.ROOT);
        return host.equals("github.com")
            || host.equals("objects.githubusercontent.com")
            || host.equals("release-assets.githubusercontent.com")
            || host.equals("github-releases.githubusercontent.com");
    }

    static String sha256Hex(byte[] data) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            byte[] digest = md.digest(data);
            return toHex(digest);
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    private static String toHex(byte[] bytes) {
        StringBuilder sb = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) sb.append(String.format(Locale.ROOT, "%02x", b & 0xff));
        return sb.toString();
    }

    static ReleaseInfo selectRelease(JSONArray releases, String currentVersion) {
        if (releases == null) return null;
        ReleaseInfo best = null;
        int[] bestVer = null;
        for (int i = 0; i < releases.length(); i++) {
            JSONObject entry = releases.optJSONObject(i);
            if (entry == null) continue;
            if (entry.optBoolean("draft", false) || entry.optBoolean("prerelease", false)) continue;
            String tag = entry.optString("tag_name", "").trim();
            int[] ver = parseVersion(tag);
            if (ver == null || !isNewer(currentVersion, tag)) continue;
            String htmlUrl = entry.optString("html_url", "").trim();
            if (!htmlUrl.equals(REPO_URL) && !htmlUrl.startsWith(REPO_URL + "/")) continue;
            JSONArray assets = entry.optJSONArray("assets");
            if (assets == null) continue;
            JSONObject chosen = null;
            String chosenUrl = "";
            for (int j = 0; j < assets.length(); j++) {
                JSONObject asset = assets.optJSONObject(j);
                if (asset == null) continue;
                String aName = asset.optString("name", "").trim();
                String dl = asset.optString("browser_download_url", "").trim();
                if (aName.toLowerCase(Locale.ROOT).endsWith(".apk") && isAllowedDownloadUrl(dl)) {
                    chosen = asset;
                    chosenUrl = dl;
                    break;
                }
            }
            if (chosen == null) continue;
            String digestRaw = chosen.optString("digest", "").trim();
            String sha = "";
            if (digestRaw.startsWith("sha256:")) {
                String hex = digestRaw.substring(7).trim().toLowerCase(Locale.ROOT);
                if (hex.length() == 64 && hex.matches("[0-9a-f]+")) sha = hex;
            }
            boolean better = bestVer == null;
            if (!better) {
                for (int k = 0; k < 4; k++) {
                    if (ver[k] != bestVer[k]) { better = ver[k] > bestVer[k]; break; }
                }
            }
            if (better) {
                bestVer = ver;
                String rName = entry.optString("name", tag).trim();
                String notes = formatReleaseNotes(entry.optString("body", ""), 8);
                best = new ReleaseInfo(tag, rName.isEmpty() ? tag : rName, htmlUrl,
                    chosen.optString("name", "Android.apk").trim(), chosenUrl, sha, chosen.optLong("size", 0), notes);
            }
        }
        return best;
    }

    static CheckResult checkWithChangelog(String currentVersion) throws Exception {
        Request req = new Request.Builder()
            .url(RELEASES_API)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Crownsoid-Android/" + currentVersion)
            .build();
        try (Response resp = HTTP.newCall(req).execute()) {
            if (resp.code() != 200 || resp.body() == null) {
                throw new IOException("GitHub HTTP " + resp.code());
            }
            String body = resp.peekBody(MAX_JSON_BYTES + 1).string();
            if (body.length() > MAX_JSON_BYTES) throw new IOException("GitHub yanıtı çok büyük");
            JSONArray arr = new JSONArray(body);
            return new CheckResult(selectRelease(arr, currentVersion), extractChangelog(arr, 3));
        }
    }

    static ReleaseInfo check(String currentVersion) throws Exception {
        return checkWithChangelog(currentVersion).available;
    }

    static File download(Context context, ReleaseInfo info, String currentVersion, IntConsumer onProgress) throws Exception {
        String url = info.downloadUrl;
        Response response = null;
        try {
            for (int hop = 0; hop < 6; hop++) {
                if (!isAllowedDownloadUrl(url)) throw new IOException("İndirme adresi doğrulanamadı");
                Request req = new Request.Builder()
                    .url(url)
                    .header("User-Agent", "Crownsoid-Android/" + currentVersion)
                    .build();
                response = HTTP.newCall(req).execute();
                int code = response.code();
                if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                    String next = response.header("Location");
                    response.close();
                    response = null;
                    if (next == null || next.isEmpty()) throw new IOException("Geçersiz yönlendirme");
                    url = next;
                    continue;
                }
                if (code != 200 || response.body() == null) {
                    throw new IOException("İndirme hatası (HTTP " + code + ")");
                }
                break;
            }
            if (response == null || response.body() == null) throw new IOException("Çok fazla yönlendirme");
            long total = response.body().contentLength();
            if (total <= 0) total = info.size;
            if (total > MAX_APK_BYTES) throw new IOException("APK dosyası çok büyük");

            File target = ApkFileProvider.updateFile(context);
            File part = new File(target.getParentFile(), "update.apk.part");
            if (part.exists()) part.delete();

            MessageDigest md = MessageDigest.getInstance("SHA-256");
            long readTotal = 0;
            int lastPct = -1;
            try (InputStream in = response.body().byteStream();
                 OutputStream out = new FileOutputStream(part)) {
                byte[] buf = new byte[32768];
                for (int n; (n = in.read(buf)) != -1; ) {
                    readTotal += n;
                    if (readTotal > MAX_APK_BYTES) throw new IOException("APK dosyası çok büyük");
                    md.update(buf, 0, n);
                    out.write(buf, 0, n);
                    if (total > 0 && onProgress != null) {
                        int pct = (int) Math.min(100, (readTotal * 100L) / total);
                        if (pct != lastPct) { lastPct = pct; onProgress.accept(pct); }
                    }
                }
            }
            String actualSha = toHex(md.digest());
            if (info.sha256 != null && !info.sha256.isEmpty() && !actualSha.equalsIgnoreCase(info.sha256)) {
                part.delete();
                throw new IOException("SHA-256 doğrulaması başarısız");
            }
            if (target.exists()) target.delete();
            if (!part.renameTo(target)) {
                part.delete();
                throw new IOException("Güncelleme dosyası kaydedilemedi");
            }
            return target;
        } finally {
            if (response != null) response.close();
        }
    }
}
