package io.github.spolzermod.yamusicrs;
public final class ThemeIdsTest {
    private static void check(boolean value, String test) {
        if (!value) throw new AssertionError(test);
    }
    public static void main(String[] args) {
        for (int id=0; id<=14; id++) {
            check(ThemeIds.valid(id), "recognized theme " + id);
            check(ThemeIds.normalize(id)==id, "stable theme " + id);
        }
        for (long id : new long[]{Long.MIN_VALUE, -1L, 15L, 99L, 4294967305L, Long.MAX_VALUE}) {
            check(!ThemeIds.valid(id), "invalid theme rejected");
            check(ThemeIds.normalize(id)==0,"invalid theme safely normalized");
        }
        System.out.println("Theme IDs: 15 stable, 6 invalid inputs rejected/normalized.");
    }
}
