package io.github.spolzermod.yamusicrs;

import java.io.File;
import java.io.FileInputStream;
import java.security.MessageDigest;
import java.util.HashSet;
import java.util.Set;
import java.util.zip.ZipFile;
import java.util.zip.ZipEntry;

/** Pure rules used before presenting the Android package installer. */
public final class UpdateRules {
    private UpdateRules() {}
    /** Pick only among already platform-verified system handlers. Never pass a resolver
     * placeholder through when it is not one of those concrete candidates. */
    public static String selectSystemComponent(String preferred, String[] systemCandidates) {
        Set<String> candidates = new HashSet<>();
        if (systemCandidates != null) {
            for (String item : systemCandidates) if (item != null && !item.isEmpty()) candidates.add(item);
        }
        if (preferred != null && candidates.contains(preferred)) return preferred;
        return candidates.size() == 1 ? candidates.iterator().next() : null;
    }
    public static boolean newerVersion(long installed, long candidate, String versionName, String expected) {
        if (installed < 0 || candidate <= installed || versionName == null || expected == null ||
            !expected.matches("(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)")) return false;
        return versionName.equals(expected) ||
                versionName.matches(java.util.regex.Pattern.quote(expected) + "-expressive\\.(0|[1-9][0-9]*)");
    }
    public static boolean sameSigners(byte[][] installed, byte[][] candidate) {
        if (installed == null || candidate == null || installed.length == 0 || installed.length != candidate.length) return false;
        boolean[] seen = new boolean[candidate.length];
        for (byte[] want : installed) {
            if (want == null || want.length == 0) return false;
            boolean found = false;
            for (int i = 0; i < candidate.length; i++) {
                if (!seen[i] && candidate[i] != null && MessageDigest.isEqual(want, candidate[i])) {
                    seen[i] = true; found = true; break;
                }
            }
            if (!found) return false;
        }
        return true;
    }
    public static boolean sha256Matches(File file, long expectedSize, String expected) throws Exception {
        if (expectedSize <= 0 || expectedSize > 512L * 1024L * 1024L ||
            expected == null || !expected.matches("[0-9A-Fa-f]{64}") || !file.isFile() || file.length() != expectedSize) return false;
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        long count=0; byte[] buffer = new byte[65536];
        try (FileInputStream in = new FileInputStream(file)) {
            int n;
            while ((n = in.read(buffer)) != -1) {
                count += n; if (count > expectedSize) return false;
                sha.update(buffer,0,n);
            }
        }
        if (count != expectedSize) return false;
        byte[] want=new byte[32];
        for(int i=0;i<32;i++) want[i]=(byte) Integer.parseInt(expected.substring(2*i,2*i+2),16);
        return MessageDigest.isEqual(want,sha.digest());
    }
    public static boolean hasAbi(File file,String abi) throws Exception {
        if (!"arm64-v8a".equals(abi) && !"x86_64".equals(abi)) return false;
        try (ZipFile zip = new ZipFile(file)) {
            ZipEntry lib=zip.getEntry("lib/"+abi+"/libyamusic.so");
            return lib!=null && !lib.isDirectory() && lib.getSize()>0;
        }
    }
}
