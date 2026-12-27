package io.github.spolzermod.yamusicrs;

import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;

/** Internal, bounded format for the owner OAuth config and authenticated session binding. */
final class OAuthVaultFormat {
    private OAuthVaultFormat() {}

    static boolean validId(String id) {
        if (id == null || id.isEmpty() || id.length() > 256) return false;
        for (int i = 0; i < id.length(); ++i) {
            char c = id.charAt(i);
            if (!(c >= 'A' && c <= 'Z' || c >= 'a' && c <= 'z' || c >= '0' && c <= '9' || c == '-' || c == '_')) return false;
        }
        return true;
    }

    static boolean validBinding(String binding) {
        if (binding == null || binding.length() != 32) return false;
        for (int i = 0; i < binding.length(); ++i) {
            char c = binding.charAt(i);
            if (!(c >= '0' && c <= '9' || c >= 'a' && c <= 'f')) return false;
        }
        return true;
    }

    static String newBinding() {
        byte[] raw = new byte[16];
        new SecureRandom().nextBytes(raw);
        char[] chars = new char[32];
        final String hex = "0123456789abcdef";
        for (int i = 0; i < raw.length; ++i) {
            chars[2*i] = hex.charAt((raw[i] & 0xff) >>> 4);
            chars[2*i+1] = hex.charAt(raw[i] & 0xf);
        }
        return new String(chars);
    }

    static boolean validSecret(String secret) {
        if(secret==null||secret.isEmpty()||secret.length()>512)return false;
        for(int i=0;i<secret.length();++i){char c=secret.charAt(i);if(c<0x21||c>0x7e)return false;}
        return true;
    }
    static byte[] configAad(String binding,String id){
        if(!validBinding(binding)||!validId(id))throw new IllegalArgumentException("Invalid configuration binding");
        return ("volna/owner/config/v2:"+binding+":"+id).getBytes(StandardCharsets.US_ASCII);
    }
    static boolean validScope(String scope) {
        return "public".equals(scope)||"rs".equals(scope);
    }
    static byte[] sessionAad(long expires,String binding,String id,boolean device,String scope) {
        if(!validBinding(binding)||!validId(id)||expires<=0||!validScope(scope))throw new IllegalArgumentException("Invalid session binding");
        return ("volna/owner/session/v5:"+expires+":"+binding+":"+id+":"+(device?"device":"pkce")+":"+scope).getBytes(StandardCharsets.US_ASCII);
    }
}
