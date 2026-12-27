package io.github.spolzermod.yamusicrs;

import android.app.Activity;
import android.os.Build;
import android.view.WindowInsetsController;
import android.view.WindowManager;

/** Цвет значков статус-бара и навигации поверх приложения. */
public final class SystemBars {
    private SystemBars() {}

    /** Deliberate root Back: keep the task and foreground playback alive. */
    public static void backgroundTask(Activity activity) {
        activity.runOnUiThread(() -> {
            if (!activity.isFinishing() && !activity.isDestroyed()) {
                activity.moveTaskToBack(true);
            }
        });
    }

    /** Activity-local display-awake flag. All Window mutations must run on UI thread. */
    public static void keepScreenOn(Activity activity, boolean keep) {
        activity.runOnUiThread(() -> {
            int flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON;
            // Do not keep a finished or destroyed activity awake.
            if (keep && !activity.isFinishing() && !activity.isDestroyed()) {
                activity.getWindow().addFlags(flag);
            } else {
                activity.getWindow().clearFlags(flag);
            }
        });
    }

    /** Android 12+ Monet tonal palettes. Return null if unavailable; the
     * interface falls back to its built-in accessible Material 3 palette. */
    public static int[] monetPalette(Activity activity, boolean light) {
        if (Build.VERSION.SDK_INT < 31) return null;
        final int[] roles = light ? new int[] {
            android.R.color.system_neutral1_10, android.R.color.system_neutral1_100,
            android.R.color.system_neutral1_200, android.R.color.system_accent1_700,
            android.R.color.system_neutral1_0, android.R.color.system_neutral1_900,
            android.R.color.system_neutral2_700, android.R.color.system_neutral2_400
        } : new int[] {
            android.R.color.system_neutral1_900, android.R.color.system_neutral1_800,
            android.R.color.system_neutral1_700, android.R.color.system_accent1_200,
            android.R.color.system_accent1_800, android.R.color.system_neutral1_100,
            android.R.color.system_neutral2_200, android.R.color.system_neutral2_500
        };
        try {
            int[] colors = new int[roles.length];
            for (int i = 0; i < roles.length; i++) colors[i] = activity.getColor(roles[i]);
            return colors;
        } catch (RuntimeException unavailable) {
            return null;
        }
    }

    /** Тёмные значки над светлым экраном, светлые над тёмным. */
    public static void setLight(Activity activity, boolean light) {
        // До Android 15 у панелей свой тёмный фон, светлые значки на нём видны всегда.
        if (Build.VERSION.SDK_INT < 35) {
            return;
        }
        activity.runOnUiThread(() -> {
            WindowInsetsController c = activity.getWindow().getInsetsController();
            if (c == null) {
                return;
            }
            int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            c.setSystemBarsAppearance(light ? mask : 0, mask);
        });
    }
}
