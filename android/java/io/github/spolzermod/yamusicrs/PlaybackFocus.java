package io.github.spolzermod.yamusicrs;

/** Owned by the main looper. Duplicate losses must not erase a pending resume. */
final class PlaybackFocus {
    private boolean interrupted;
    private boolean returning;
    boolean returning() { return returning; }
    boolean waiting() { return interrupted || returning; }
    boolean interrupt(boolean playing) {
        if (interrupted || (!playing && !returning)) return false;
        returning = false;
        interrupted = true;
        return true;
    }
    boolean gain() {
        if (!interrupted) return false;
        interrupted = false;
        returning = true;
        return true;
    }
    void cancel() { interrupted = returning = false; }
}
