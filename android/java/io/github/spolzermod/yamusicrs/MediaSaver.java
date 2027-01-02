package io.github.spolzermod.yamusicrs;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Scoped Storage helper for saving downloaded audio files to Music/Яндекс Музыка or Download/Volna on Android 10+. */
public final class MediaSaver {
    private static final String MUSIC_BASE_FOLDER = "Яндекс Музыка";
    private static final String DOWNLOADS_BASE_FOLDER = "Volna";
    private static final int MAX_LIST_ITEMS = 2500;

    private MediaSaver() {}

    private static String normalizeSubdir(String raw) {
        if (raw == null || raw.isEmpty()) return "";
        String normalized = raw.replace('\\', '/');
        StringBuilder out = new StringBuilder();
        for (String part : normalized.split("/")) {
            if (part.isEmpty() || ".".equals(part) || "..".equals(part)) continue;
            if (out.length() > 0) out.append('/');
            out.append(part);
        }
        return out.toString();
    }

    private static String basePrefix(boolean useDownloads) {
        return useDownloads
                ? Environment.DIRECTORY_DOWNLOADS + "/" + DOWNLOADS_BASE_FOLDER
                : Environment.DIRECTORY_MUSIC + "/" + MUSIC_BASE_FOLDER;
    }

    private static String relativeDir(String subdir, boolean useDownloads) {
        String clean = normalizeSubdir(subdir);
        String prefix = basePrefix(useDownloads);
        return clean.isEmpty() ? prefix + "/" : prefix + "/" + clean + "/";
    }

    private static Uri collectionUri(boolean useDownloads) {
        return useDownloads
                ? MediaStore.Downloads.EXTERNAL_CONTENT_URI
                : MediaStore.Audio.Media.EXTERNAL_CONTENT_URI;
    }

    private static String mimeForName(String name) {
        String low = name == null ? "" : name.toLowerCase(Locale.ROOT);
        if (low.endsWith(".flac")) return "audio/flac";
        if (low.endsWith(".m4a")) return "audio/mp4";
        if (low.endsWith(".aac")) return "audio/aac";
        if (low.endsWith(".ogg")) return "audio/ogg";
        if (low.endsWith(".opus")) return "audio/opus";
        if (low.endsWith(".wav")) return "audio/wav";
        return "audio/mpeg";
    }

    /**
     * Inserts a downloaded audio file into MediaStore.Audio.Media or MediaStore.Downloads on API 29+.
     * Returns "ok:<relativePath>", "legacy" on API &lt; 29, or "err:<reason>".
     */
    public static String saveAudio(
            Context context,
            String sourcePath,
            String relativeSubdir,
            String displayName,
            String title,
            String artist,
            String album,
            boolean useDownloads
    ) {
        if (Build.VERSION.SDK_INT < 29) {
            return "legacy";
        }
        File src = new File(sourcePath);
        if (!src.isFile() || src.length() == 0) {
            return "err:empty source file";
        }
        String relDir = relativeDir(relativeSubdir, useDownloads);
        ContentResolver resolver = context.getContentResolver();
        ContentValues values = new ContentValues();
        values.put(MediaStore.MediaColumns.DISPLAY_NAME, displayName);
        values.put(MediaStore.MediaColumns.MIME_TYPE, mimeForName(displayName));
        values.put(MediaStore.MediaColumns.RELATIVE_PATH, relDir);
        values.put(MediaStore.MediaColumns.IS_PENDING, 1);
        if (!useDownloads) {
            values.put(MediaStore.Audio.Media.IS_MUSIC, 1);
            if (title != null && !title.isEmpty()) values.put(MediaStore.Audio.Media.TITLE, title);
            if (artist != null && !artist.isEmpty()) values.put(MediaStore.Audio.Media.ARTIST, artist);
            if (album != null && !album.isEmpty()) values.put(MediaStore.Audio.Media.ALBUM, album);
        }

        Uri uri = null;
        try {
            uri = resolver.insert(collectionUri(useDownloads), values);
            if (uri == null) {
                return "err:MediaStore insert returned null";
            }
            try (InputStream in = new FileInputStream(src);
                 OutputStream out = resolver.openOutputStream(uri)) {
                if (out == null) {
                    throw new IOException("openOutputStream returned null");
                }
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = in.read(buf)) != -1) {
                    out.write(buf, 0, n);
                }
                out.flush();
            }
            ContentValues done = new ContentValues();
            done.put(MediaStore.MediaColumns.IS_PENDING, 0);
            resolver.update(uri, done, null, null);
            return "ok:" + relDir + displayName;
        } catch (IOException | RuntimeException e) {
            if (uri != null) {
                try {
                    resolver.delete(uri, null, null);
                } catch (RuntimeException ignored) {}
            }
            return "err:" + e.getMessage();
        }
    }

    /** Returns true if any candidate filename already exists in the chosen folder via MediaStore. */
    public static boolean existsAudio(Context context, String relativeSubdir, String[] fileNames, boolean useDownloads) {
        if (Build.VERSION.SDK_INT < 29 || fileNames == null || fileNames.length == 0) {
            return false;
        }
        String relWithSlash = relativeDir(relativeSubdir, useDownloads);
        String relNoSlash = relWithSlash.endsWith("/") ? relWithSlash.substring(0, relWithSlash.length() - 1) : relWithSlash;
        StringBuilder placeholders = new StringBuilder();
        String[] args = new String[2 + fileNames.length];
        args[0] = relWithSlash;
        args[1] = relNoSlash;
        for (int i = 0; i < fileNames.length; i++) {
            if (i > 0) placeholders.append(',');
            placeholders.append('?');
            args[2 + i] = fileNames[i];
        }
        String selection = "(" + MediaStore.MediaColumns.RELATIVE_PATH + "=? OR " + MediaStore.MediaColumns.RELATIVE_PATH + "=?)"
                + " AND " + MediaStore.MediaColumns.DISPLAY_NAME + " IN (" + placeholders + ")"
                + " AND " + MediaStore.MediaColumns.SIZE + ">0";
        try (Cursor cursor = context.getContentResolver().query(
                collectionUri(useDownloads),
                new String[]{MediaStore.MediaColumns._ID},
                selection,
                args,
                null
        )) {
            return cursor != null && cursor.moveToFirst();
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    private static void collect(Context context, boolean useDownloads, String labelPrefix, List<String> out) {
        String prefix = basePrefix(useDownloads);
        String selection = "(" + MediaStore.MediaColumns.RELATIVE_PATH + "=? OR "
                + MediaStore.MediaColumns.RELATIVE_PATH + "=? OR "
                + MediaStore.MediaColumns.RELATIVE_PATH + " LIKE ?)"
                + " AND " + MediaStore.MediaColumns.SIZE + ">0";
        String[] args = new String[]{prefix, prefix + "/", prefix + "/%"};
        try (Cursor cursor = context.getContentResolver().query(
                collectionUri(useDownloads),
                new String[]{MediaStore.MediaColumns.RELATIVE_PATH, MediaStore.MediaColumns.DISPLAY_NAME},
                selection,
                args,
                null
        )) {
            if (cursor == null) return;
            int relIdx = cursor.getColumnIndex(MediaStore.MediaColumns.RELATIVE_PATH);
            int nameIdx = cursor.getColumnIndex(MediaStore.MediaColumns.DISPLAY_NAME);
            while (cursor.moveToNext() && out.size() < MAX_LIST_ITEMS) {
                String rel = relIdx >= 0 ? cursor.getString(relIdx) : null;
                String name = nameIdx >= 0 ? cursor.getString(nameIdx) : null;
                if (name == null || name.isEmpty()) continue;
                String sub = "";
                if (rel != null && rel.startsWith(prefix)) {
                    sub = normalizeSubdir(rel.substring(prefix.length()));
                }
                String item = sub.isEmpty() ? name : sub + "/" + name;
                out.add(labelPrefix.isEmpty() ? item : labelPrefix + item);
            }
        } catch (RuntimeException ignored) {}
    }

    /** Lists saved audio files from both Music/Яндекс Музыка and Download/Volna via MediaStore on API 29+. */
    public static String[] listSaved(Context context) {
        if (Build.VERSION.SDK_INT < 29) {
            return new String[0];
        }
        List<String> out = new ArrayList<>();
        collect(context, false, "", out);
        collect(context, true, "Загрузки/", out);
        return out.toArray(new String[0]);
    }
}
