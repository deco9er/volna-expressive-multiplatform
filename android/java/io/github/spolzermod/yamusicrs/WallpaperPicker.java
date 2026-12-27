package io.github.spolzermod.yamusicrs;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Matrix;
import android.media.ExifInterface;
import android.net.Uri;
import android.os.Bundle;
import android.util.AtomicFile;
import android.view.Gravity;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.concurrent.atomic.AtomicBoolean;

/** Private, explicit system image-picker bridge. Only the selected image can be read. */
public final class WallpaperPicker extends Activity {
    private static final int REQUEST_IMAGE = 71;
    private static final long MAX_INPUT_BYTES = 32L * 1024L * 1024L;
    private static final long MAX_OUTPUT_BYTES = 8L * 1024L * 1024L;
    private static final int MAX_DIMENSION = 1440;
    private static final AtomicBoolean OPEN = new AtomicBoolean(false);
    private static final Object STORE_LOCK = new Object();
    private volatile boolean processing;
    private volatile boolean cancelled;

    private static AtomicFile store(Context context) {
        return new AtomicFile(new File(context.getFilesDir(), "wallpaper.jpg"));
    }

    /** Called via JNI on NativeActivity's event thread, not Android's UI thread. */
    public static boolean launch(Activity from) {
        if (from.isFinishing() || from.isDestroyed() || !OPEN.compareAndSet(false, true)) return false;
        from.runOnUiThread(() -> {
            try {
                from.startActivity(new Intent(from, WallpaperPicker.class));
            } catch (RuntimeException e) {
                OPEN.set(false);
                Toast.makeText(from, "Не удалось открыть выбор изображения", Toast.LENGTH_SHORT).show();
            }
        });
        return true;
    }

    /** Resolves AtomicFile recovery before Rust reads the app-private, canonical output. */
    public static String path(Context context) {
        // If Android killed us mid-import, remove only stale private import temporaries.
        if (!OPEN.get()) {
            File[] leftovers = context.getCacheDir().listFiles((dir, name) ->
                    name.startsWith("wallpaper-") && name.endsWith(".image"));
            if (leftovers != null) for (File leftover : leftovers) leftover.delete();
        }
        synchronized (STORE_LOCK) {
            AtomicFile file = store(context);
            try (FileInputStream in = file.openRead()) {
                long size = in.getChannel().size();
                return size > 0 && size <= MAX_OUTPUT_BYTES ? file.getBaseFile().getPath() : "";
            } catch (IOException | RuntimeException e) { return ""; }
        }
    }

    public static boolean reset(Context context) {
        synchronized (STORE_LOCK) {
            AtomicFile file = store(context);
            file.delete();
            File base = file.getBaseFile();
            return !base.exists() && !new File(base.getPath() + ".bak").exists()
                    && !new File(base.getPath() + ".new").exists();
        }
    }

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        OPEN.set(true);
        TextView message = new TextView(this);
        message.setText("Выбор обоев…");
        message.setGravity(Gravity.CENTER);
        message.setTextSize(17);
        setContentView(message);
        if (saved != null && saved.getBoolean("processing")) {
            // Process death during a decode does not replay a transient URI grant.
            finish();
            return;
        }
        if (saved != null) return;
        Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        picker.addCategory(Intent.CATEGORY_OPENABLE);
        picker.setType("image/*");
        picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try { startActivityForResult(picker, REQUEST_IMAGE); }
        catch (RuntimeException e) { finishWithMessage("Не удалось открыть выбор изображения"); }
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        out.putBoolean("processing", processing);
        super.onSaveInstanceState(out);
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_IMAGE) return;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) { finish(); return; }
        Uri selected = data.getData();
        if (!"content".equals(selected.getScheme())) {
            finishWithMessage("Выберите изображение через системную галерею");
            return;
        }
        processing = true;
        // Do not request persistent URI permission: a normalized private copy is all we keep.
        new Thread(() -> {
            boolean success = false;
            File input = null;
            Bitmap decoded = null, oriented = null;
            try {
                input = File.createTempFile("wallpaper-", ".image", getCacheDir());
                try (InputStream source = getContentResolver().openInputStream(selected);
                     FileOutputStream target = new FileOutputStream(input)) {
                    if (source == null) throw new IOException("no image");
                    byte[] buffer = new byte[32 * 1024];
                    long size = 0;
                    int count;
                    while ((count = source.read(buffer)) != -1) {
                        if (cancelled || isFinishing() || isDestroyed()) throw new IOException("cancelled");
                        size += count;
                        if (size > MAX_INPUT_BYTES) throw new IOException("image too large");
                        target.write(buffer, 0, count);
                    }
                    if (size == 0) throw new IOException("empty image");
                }
                BitmapFactory.Options bounds = new BitmapFactory.Options();
                bounds.inJustDecodeBounds = true;
                BitmapFactory.decodeFile(input.getPath(), bounds);
                if (bounds.outWidth <= 0 || bounds.outHeight <= 0 || bounds.outWidth > 16384
                        || bounds.outHeight > 16384 || (long) bounds.outWidth * bounds.outHeight > 100_000_000L) {
                    throw new IOException("invalid image dimensions");
                }
                BitmapFactory.Options options = new BitmapFactory.Options();
                options.inPreferredConfig = Bitmap.Config.ARGB_8888;
                options.inSampleSize = 1;
                // Bound the allocation before decoding (not merely scaling an enormous bitmap afterwards).
                while (Math.max(bounds.outWidth, bounds.outHeight) / options.inSampleSize > MAX_DIMENSION) {
                    options.inSampleSize *= 2;
                }
                decoded = BitmapFactory.decodeFile(input.getPath(), options);
                if (decoded == null || decoded.getWidth() > MAX_DIMENSION + 1 || decoded.getHeight() > MAX_DIMENSION + 1)
                    throw new IOException("decode failed");
                oriented = orient(decoded, input);
                if (cancelled || isFinishing() || isDestroyed()) throw new IOException("cancelled");
                synchronized (STORE_LOCK) {
                    AtomicFile file = store(this);
                    FileOutputStream output = null;
                    try {
                        output = file.startWrite();
                        if (!oriented.compress(Bitmap.CompressFormat.JPEG, 90, output)) throw new IOException("encode failed");
                        if (output.getChannel().size() > MAX_OUTPUT_BYTES || cancelled || isFinishing() || isDestroyed())
                            throw new IOException("output too large or cancelled");
                        long size = output.getChannel().size();
                        file.finishWrite(output);
                        output = null;
                        // A failed filesystem rename may only be logged by AtomicFile.
                        success = file.getBaseFile().isFile() && file.getBaseFile().length() == size;
                    } finally { if (output != null) file.failWrite(output); }
                }
            } catch (IOException | RuntimeException | OutOfMemoryError e) {
                // Keep the previous wallpaper on any malformed/oversized image or write failure.
            } finally {
                if (oriented != null && oriented != decoded) oriented.recycle();
                if (decoded != null) decoded.recycle();
                if (input != null) input.delete();
                final boolean ok = success;
                runOnUiThread(() -> {
                    processing = false;
                    if (!isFinishing() && !isDestroyed()) finishWithMessage(ok
                            ? "Обои сохранены" : "Не удалось открыть изображение. Выберите другое, до 32 МБ");
                });
            }
        }, "wallpaper-import").start();
    }

    private static Bitmap orient(Bitmap bitmap, File input) {
        try {
            ExifInterface exif = new ExifInterface(input.getPath());
            int orientation = exif.getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL);
            Matrix matrix = new Matrix();
            switch (orientation) {
                case ExifInterface.ORIENTATION_FLIP_HORIZONTAL: matrix.setScale(-1, 1); break;
                case ExifInterface.ORIENTATION_ROTATE_180: matrix.setRotate(180); break;
                case ExifInterface.ORIENTATION_FLIP_VERTICAL: matrix.setScale(1, -1); break;
                case ExifInterface.ORIENTATION_TRANSPOSE: matrix.setRotate(90); matrix.postScale(-1, 1); break;
                case ExifInterface.ORIENTATION_ROTATE_90: matrix.setRotate(90); break;
                case ExifInterface.ORIENTATION_TRANSVERSE: matrix.setRotate(-90); matrix.postScale(-1, 1); break;
                case ExifInterface.ORIENTATION_ROTATE_270: matrix.setRotate(-90); break;
                default: return bitmap;
            }
            return Bitmap.createBitmap(bitmap, 0, 0, bitmap.getWidth(), bitmap.getHeight(), matrix, true);
        } catch (IOException | RuntimeException e) { return bitmap; }
    }

    private void finishWithMessage(String text) {
        Toast.makeText(this, text, Toast.LENGTH_SHORT).show();
        finish();
    }

    @Override public void onBackPressed() {
        cancelled = true;
        super.onBackPressed();
    }

    @Override protected void onDestroy() {
        OPEN.set(false);
        super.onDestroy();
    }
}
