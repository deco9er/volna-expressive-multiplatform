package io.github.spolzermod.yamusicrs;

public final class PlaybackFocusTest {
    private static void check(boolean value, String message) {
        if (!value) throw new AssertionError(message);
    }
    public static void main(String[] args) {
        PlaybackFocus f = new PlaybackFocus();
        check(!f.gain(), "unsolicited gain");
        check(!f.interrupt(false), "already paused");
        check(f.interrupt(true), "pause current track");
        check(!f.interrupt(false) && f.waiting(), "duplicate loss after UI pause");
        check(f.gain() && f.returning(), "resume exactly once");
        check(!f.gain(), "duplicate gain");
        check(f.interrupt(false), "interruption before play confirmation");
        check(f.gain(), "second return");
        f.cancel();
        check(!f.waiting(), "playing confirmed");
        check(f.interrupt(true), "new interruption");
        f.cancel();
        check(!f.gain(), "manual pause, unplug, permanent loss or logout");
        System.out.println("Playback focus transitions passed");
    }
}
