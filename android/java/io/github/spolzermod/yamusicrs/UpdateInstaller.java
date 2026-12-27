package io.github.spolzermod.yamusicrs;

import android.app.Activity;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.ResolveInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.io.File;
import java.util.Arrays;
import java.util.ArrayList;

/** Explicit app update action. No install session commits or automatic installs. */
public final class UpdateInstaller {
    private static final String RELEASE_PACKAGE="io.github.spolzermod.yamusicrs.expressive.release";
    private UpdateInstaller(){}
    private static int signatureFlags(){
        return Build.VERSION.SDK_INT>=28 ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES;
    }
    private static byte[][] signers(PackageInfo p){
        Signature[] sig=Build.VERSION.SDK_INT>=28
            ? (p.signingInfo==null ? null : p.signingInfo.getApkContentsSigners()) : p.signatures;
        if(sig==null)return null;
        byte[][] values=new byte[sig.length][];
        for(int i=0;i<sig.length;i++)values[i]=sig[i].toByteArray();
        return values;
    }
    private static long code(PackageInfo p){
        return Build.VERSION.SDK_INT>=28 ? p.getLongVersionCode() : (long)p.versionCode;
    }

    private static String safeSystemComponent(ResolveInfo resolved) {
        if (resolved == null) return null;
        ActivityInfo info = resolved.activityInfo;
        if (info == null || info.applicationInfo == null || info.packageName == null || info.name == null
                || !info.exported || !info.enabled || !info.applicationInfo.enabled
                || !info.packageName.equals(info.applicationInfo.packageName)) return null;
        int systemFlags = ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_UPDATED_SYSTEM_APP;
        if ((info.applicationInfo.flags & systemFlags) == 0) return null;
        return new ComponentName(info.packageName, info.name).flattenToString();
    }

    /** Reject handlers outside Android's system-only resolver, including third-party
     * APK viewer apps and an ambiguous chooser. Never grant the URI to them. */
    private static boolean targetSystem(PackageManager pm, Intent intent) {
        int flags = PackageManager.MATCH_DEFAULT_ONLY | PackageManager.MATCH_SYSTEM_ONLY;
        ArrayList<String> candidates = new ArrayList<>();
        for (ResolveInfo resolved : pm.queryIntentActivities(intent, flags)) {
            String component = safeSystemComponent(resolved);
            if (component != null) candidates.add(component);
        }
        String preferred = safeSystemComponent(pm.resolveActivity(intent, flags));
        String target = UpdateRules.selectSystemComponent(preferred, candidates.toArray(new String[0]));
        if (target == null) return false;
        ComponentName component = ComponentName.unflattenFromString(target);
        if (component == null) return false;
        intent.setComponent(component);
        return true;
    }

    /** Called only after user explicitly taps install; returns status, never modifies permissions. */
    public static String open(Activity activity,String path,String expectedVersion,String sha256,long size,String abi){
        try {
            if(activity==null || activity.isFinishing() || !RELEASE_PACKAGE.equals(activity.getPackageName()))return "wrong-lineage";
            File apk=new File(path).getAbsoluteFile();
            if(!UpdateApkProvider.validFile(activity,apk) || !UpdateRules.sha256Matches(apk,size,sha256))return "hash";
            if(!Arrays.asList(Build.SUPPORTED_ABIS).contains(abi) || !UpdateRules.hasAbi(apk,abi))return "abi";
            PackageManager pm=activity.getPackageManager();
            PackageInfo incoming=pm.getPackageArchiveInfo(apk.getPath(),signatureFlags());
            PackageInfo current=pm.getPackageInfo(RELEASE_PACKAGE,signatureFlags());
            if(incoming==null || !RELEASE_PACKAGE.equals(incoming.packageName) ||
                !UpdateRules.newerVersion(code(current),code(incoming),incoming.versionName,expectedVersion))return "version";
            if(!UpdateRules.sameSigners(signers(current),signers(incoming)))return "signature";
            if(!activity.hasWindowFocus())return "background";
            if(!pm.canRequestPackageInstalls()){
                // This opens the per-app Android permission screen only on the install tap.
                Intent settings = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:"+RELEASE_PACKAGE));
                if (!targetSystem(pm, settings)) return "unavailable";
                activity.startActivity(settings);
                return "permission";
            }
            Uri uri=new Uri.Builder().scheme("content").authority(RELEASE_PACKAGE+".updates")
                .appendPath("release").appendPath(apk.getParentFile().getName()).appendPath(apk.getName()).build();
            Intent intent=new Intent(Intent.ACTION_INSTALL_PACKAGE);
            intent.setDataAndType(uri,"application/vnd.android.package-archive");
            intent.setClipData(ClipData.newRawUri("Volna APK",uri));
            if (!targetSystem(pm, intent)) return "unavailable";
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            activity.startActivity(intent); // Android displays its own confirmation, user must accept.
            return "installer";
        }catch(Exception e){return "unavailable";}
    }
}
