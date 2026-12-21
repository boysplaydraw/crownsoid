package dev.crownsoid;

import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.*;

/** Minimal read-only ContentProvider serving only cache/updates/update.apk. */
public final class ApkFileProvider extends ContentProvider {
    static final String UPDATE_DIR = "updates";
    static final String UPDATE_NAME = "update.apk";

    static Uri updateUri(Context context) {
        return Uri.parse("content://" + context.getPackageName() + ".apkprovider/" + UPDATE_NAME);
    }

    static File updateFile(Context context) {
        File dir = new File(context.getCacheDir(), UPDATE_DIR);
        if (!dir.exists()) dir.mkdirs();
        return new File(dir, UPDATE_NAME);
    }

    private File resolve(Uri uri) throws FileNotFoundException {
        Context ctx = getContext();
        if (ctx == null || uri == null || !UPDATE_NAME.equals(uri.getLastPathSegment())) {
            throw new FileNotFoundException("Not found");
        }
        File file = new File(new File(ctx.getCacheDir(), UPDATE_DIR), UPDATE_NAME);
        if (!file.isFile()) throw new FileNotFoundException("Update APK missing");
        return file;
    }

    @Override public boolean onCreate() { return true; }

    @Override public String getType(Uri uri) {
        return "application/vnd.android.package-archive";
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) throw new SecurityException("Read-only provider");
        return ParcelFileDescriptor.open(resolve(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override public Cursor query(Uri uri, String[] projection, String sel, String[] selArgs, String sort) {
        try {
            File f = resolve(uri);
            String[] cols = projection != null ? projection : new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
            Object[] vals = new Object[cols.length];
            for (int i = 0; i < cols.length; i++) {
                if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) vals[i] = "Crownsoid-Update.apk";
                else if (OpenableColumns.SIZE.equals(cols[i])) vals[i] = f.length();
            }
            MatrixCursor cursor = new MatrixCursor(cols, 1);
            cursor.addRow(vals);
            return cursor;
        } catch (FileNotFoundException e) {
            return new MatrixCursor(projection != null ? projection : new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, 0);
        }
    }

    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String sel, String[] selArgs) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String sel, String[] selArgs) { throw new UnsupportedOperationException(); }
}
