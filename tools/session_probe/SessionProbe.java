package volna.qa;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.os.Bundle;
import io.github.spolzermod.yamusicrs.SessionStore;

/**
 * Test-only instrumentation in an independent package. No Internet permission, no user data.
 * Two same-signature probe APKs with different versionCodes exercise an in-place OS update.
 */
public final class SessionProbe extends Instrumentation {
    private String phase;
    public void onCreate(Bundle args) { super.onCreate(args); phase=args.getString("phase"); start(); }
    private static void check(boolean ok,String name){ if(!ok) throw new AssertionError(name); }
    private static SQLiteDatabase db(Context c) {
        return SQLiteDatabase.openDatabase(c.getDatabasePath("volna_state.db").toString(),null,SQLiteDatabase.OPEN_READWRITE);
    }
    private static byte[] iv(Context c) {
        try(SQLiteDatabase db=db(c); Cursor row=db.rawQuery("SELECT iv FROM session",null)) { check(row.moveToFirst(),"missing session row"); return row.getBlob(0); }
    }
    @Override public void onStart() {
        Bundle result=new Bundle();
        try {
            Context c=getTargetContext();
            check(c.getPackageName().equals("dev.volna.synthetic.sessionprobe"),"unexpected test package");
            String fake="TEST_ONLY_NOT_A_REAL_OAUTH_TOKEN";
            if ("init".equals(phase)) {
                check(SessionStore.clearSession(c),"empty logout");
                check("".equals(SessionStore.loadSession(c)),"empty restore");
                check(SessionStore.setTheme(c,8) && !SessionStore.setTheme(c,99),"theme validation");
                check(SessionStore.saveSession(c,fake,0),"persist");
                byte[] oldIv=iv(c);
                check(SessionStore.saveSession(c,fake,0),"replace");
                check(!java.util.Arrays.equals(oldIv,iv(c)),"fresh IV");
                check(fake.equals(SessionStore.loadSession(c)),"roundtrip");
                // Turn the synthetic DB into a v1 fixture. No destructive operation runs on the real app.
                try(SQLiteDatabase d=db(c)) { d.execSQL("DROP TABLE settings"); d.setVersion(1); }
            } else if ("upgrade".equals(phase)) {
                check(fake.equals(SessionStore.loadSession(c)),"restore after APK update + migration");
                check(SessionStore.getTheme(c)==0 && SessionStore.setTheme(c,8),"new settings table");
                check(!SessionStore.saveSession(c,fake,1),"reject already-expired");
                long expires=System.currentTimeMillis()/1000L+2;
                check(SessionStore.saveSession(c,fake,expires),"persist expiring token");
                while(System.currentTimeMillis()/1000L<expires) android.os.SystemClock.sleep(120);
                check("".equals(SessionStore.loadSession(c)),"expired locally");
                check(SessionStore.saveSession(c,fake,0),"reset fixture");
                try(SQLiteDatabase d=db(c)) {
                    ContentValues row=new ContentValues(); row.put("expires",2147483647L); d.update("session",row,"slot=1",null);
                }
                check(SessionStore.loadSession(c)==null,"tampered expiry must fail authentication");
                check(SessionStore.clearSession(c),"logout");
            } else if ("restart".equals(phase)) {
                check("".equals(SessionStore.loadSession(c)),"logout survives restart");
                check(SessionStore.getTheme(c)==8,"theme survives logout and restart");
            } else throw new AssertionError("invalid phase");
            result.putString("stream","PASS "+phase); finish(Activity.RESULT_OK,result);
        } catch(Throwable failure) { result.putString("stream","FAIL "+phase+": "+failure.getClass().getSimpleName()); finish(Activity.RESULT_CANCELED,result); }
    }
}
