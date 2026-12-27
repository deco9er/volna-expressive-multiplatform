package io.github.spolzermod.yamusicrs;

/** Stable app-local preference IDs; existing 0–8 are never renumbered. */
final class ThemeIds {
    private ThemeIds() {}
    static final int MAX_THEME_ID = 14;
    static boolean valid(long value) { return value >= 0L && value <= MAX_THEME_ID; }
    static int normalize(long value) { return valid(value) ? (int)value : 0; }
}
