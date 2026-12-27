package io.github.spolzermod.yamusicrs;

import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.database.sqlite.SQLiteOpenHelper;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.Arrays;
import java.util.ArrayList;
import java.util.Enumeration;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Account data stays in this app's sandbox. There is deliberately no backup or cross-app import. */
public final class SessionStore {
    private SessionStore() {}
    private static final String DB = "volna_state.db";
    private static final String OLD_SESSION_ALIAS = "volna.session.aes.v1";
    private static final String OLD_OAUTH_PREFIX = "volna.oauth.aes.v1.";
    private static final String OLD_PKCE_PREFIX = "volna.pkce.session.aes.v2.";
    private static final String CONFIG_PREFIX = "volna.owner.oauth.aes.v2.";
    private static final String OLD_OWNER_SESSION_PREFIX = "volna.owner.session.aes.v3.";
    private static final String SESSION_PREFIX = "volna.owner.session.aes.v4.";
    private static final String STORE = "AndroidKeyStore";
    private static Helper instance;

    private static final class Helper extends SQLiteOpenHelper {
        Helper(Context context) { super(context.getApplicationContext(), DB, null, 6); }
        private void createSession(SQLiteDatabase db) {
            db.execSQL("CREATE TABLE session (slot INTEGER PRIMARY KEY CHECK(slot=1), iv BLOB NOT NULL, ciphertext BLOB NOT NULL, expires INTEGER NOT NULL CHECK(expires>0), binding TEXT NOT NULL CHECK(length(binding)=32), scope TEXT NOT NULL CHECK(scope IN ('public','rs')))");
        }
        private void createSettings(SQLiteDatabase db) {
            db.execSQL("CREATE TABLE settings (name TEXT PRIMARY KEY NOT NULL, value INTEGER NOT NULL)");
        }
        private void createConfig(SQLiteDatabase db) {
            db.execSQL("CREATE TABLE owner_config (slot INTEGER PRIMARY KEY CHECK(slot=1), client_id TEXT NOT NULL CHECK(length(client_id)>0 AND length(client_id)<=256), binding TEXT NOT NULL CHECK(length(binding)=32), mode INTEGER NOT NULL CHECK(mode IN (0,1)), iv BLOB, ciphertext BLOB, CHECK((mode=0 AND iv IS NULL AND ciphertext IS NULL) OR (mode=1 AND iv IS NOT NULL AND ciphertext IS NOT NULL AND length(iv)=12 AND length(ciphertext) BETWEEN 17 AND 528)))");
        }
        @Override public void onCreate(SQLiteDatabase db) {
            createSession(db); createSettings(db); createConfig(db);
        }
        @Override public void onConfigure(SQLiteDatabase db) {
            try(Cursor ignored=db.rawQuery("PRAGMA secure_delete=ON",null)){ignored.moveToFirst();}
        }
        @Override public void onUpgrade(SQLiteDatabase db,int oldVersion,int newVersion) {
            if(oldVersion<1||oldVersion>5||newVersion!=6)throw new IllegalStateException("Unsupported schema transition");
            if(oldVersion==5){
                // Old session ciphertext has no authenticated scope provenance.
                // Preserve the owner config envelope and key without decrypting it.
                try { removeUnprovenSessionKeys(); }
                catch(Exception unavailable){throw new IllegalStateException("Retired session keys unavailable");}
                db.execSQL("DROP TABLE session");
                createSession(db);
                return;
            }
            // Only the v4 public ID may be retained. Never decrypt a legacy v3 secret.
            String id=null;
            if(oldVersion==4){
                try(Cursor row=db.rawQuery("SELECT client_id FROM pkce_config WHERE slot=1",null)){
                    if(row.moveToFirst()&&OAuthVaultFormat.validId(row.getString(0)))id=row.getString(0);
                }
            }
            // Revoke retired keys before migration commits. A crash or rollback cannot
            // revive old grants, even if an old ciphertext remains recoverable on disk.
            try { removeRetiredKeys(null); }
            catch(Exception unavailable){throw new IllegalStateException("Retired keys unavailable");}
            if(oldVersion==1)createSettings(db);
            db.execSQL("DROP TABLE IF EXISTS oauth_config");
            db.execSQL("DROP TABLE IF EXISTS pkce_config");
            db.execSQL("DROP TABLE session");
            createSession(db);createConfig(db);
            if(id!=null){
                ContentValues row=new ContentValues();
                row.put("slot",1);row.put("client_id",id);row.put("binding",OAuthVaultFormat.newBinding());row.put("mode",0);
                db.insertOrThrow("owner_config",null,row);
            }
        }
    }
    private static synchronized Helper helper(Context context) {
        if(instance==null)instance=new Helper(context);return instance;
    }
    private static KeyStore keyStore() throws Exception {
        KeyStore ks=KeyStore.getInstance(STORE);ks.load(null);return ks;
    }
    private static SecretKey key(String alias,boolean create)throws Exception{
        KeyStore ks=keyStore();
        SecretKey existing=(SecretKey)ks.getKey(alias,null);
        if(existing!=null||!create)return existing;
        KeyGenerator kg=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,STORE);
        kg.init(new KeyGenParameterSpec.Builder(alias,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setRandomizedEncryptionRequired(true).setKeySize(256).build());
        return kg.generateKey();
    }
    private static String alias(String prefix,String binding){
        if(!OAuthVaultFormat.validBinding(binding))throw new IllegalArgumentException("Invalid configuration binding");
        return prefix+binding;
    }
    private static void removeKey(String name)throws Exception{
        KeyStore ks=keyStore();
        if(ks.containsAlias(name))ks.deleteEntry(name);
        if(ks.containsAlias(name))throw new IllegalStateException("Key removal failed");
    }
    private static void removeUnprovenSessionKeys()throws Exception{
        KeyStore ks=keyStore();
        ArrayList<String> obsolete=new ArrayList<>();
        for(Enumeration<String> names=ks.aliases();names.hasMoreElements();){
            String name=names.nextElement();
            if(name.equals(OLD_SESSION_ALIAS)||name.startsWith(OLD_OAUTH_PREFIX)||name.startsWith(OLD_PKCE_PREFIX)||name.startsWith(OLD_OWNER_SESSION_PREFIX))obsolete.add(name);
        }
        for(String name:obsolete){ks.deleteEntry(name);if(ks.containsAlias(name))throw new IllegalStateException("Key removal failed");}
    }
    private static void removeRetiredKeys(String keepBinding)throws Exception{
        KeyStore ks=keyStore();
        ArrayList<String> obsolete=new ArrayList<>();
        for(Enumeration<String> names=ks.aliases();names.hasMoreElements();){
            String name=names.nextElement();
            boolean old=name.equals(OLD_SESSION_ALIAS)||name.startsWith(OLD_OAUTH_PREFIX)||name.startsWith(OLD_PKCE_PREFIX)||name.startsWith(OLD_OWNER_SESSION_PREFIX);
            boolean ours=name.startsWith(CONFIG_PREFIX)||name.startsWith(SESSION_PREFIX);
            boolean keep=keepBinding!=null&&(name.equals(alias(CONFIG_PREFIX,keepBinding))||name.equals(alias(SESSION_PREFIX,keepBinding)));
            if(old||(ours&&!keep))obsolete.add(name);
        }
        for(String name:obsolete){ks.deleteEntry(name);if(ks.containsAlias(name))throw new IllegalStateException("Key removal failed");}
    }
    private static final class Config {
        final String binding,id,secret;
        Config(String binding,String id,String secret){this.binding=binding;this.id=id;this.secret=secret;}
        boolean device(){return secret!=null;}
    }
    private static Config readConfig(SQLiteDatabase db)throws Exception{
        try(Cursor row=db.rawQuery("SELECT binding,client_id,mode,iv,ciphertext FROM owner_config WHERE slot=1",null)){
            if(!row.moveToFirst())return null;
            String binding=row.getString(0),id=row.getString(1);int mode=row.getInt(2);
            if(!OAuthVaultFormat.validBinding(binding)||!OAuthVaultFormat.validId(id))throw new IllegalStateException("Invalid owner configuration");
            if(mode==0){
                if(!row.isNull(3)||!row.isNull(4))throw new IllegalStateException("Invalid PKCE configuration");
                return new Config(binding,id,null);
            }
            byte[] iv=row.getBlob(3), encrypted=row.getBlob(4);
            if(mode!=1||iv==null||iv.length!=12||encrypted==null||encrypted.length<17||encrypted.length>528)throw new IllegalStateException("Invalid credential envelope");
            SecretKey k=key(alias(CONFIG_PREFIX,binding),false);
            if(k==null)throw new IllegalStateException("Credential key unavailable");
            Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.DECRYPT_MODE,k,new GCMParameterSpec(128,iv));c.updateAAD(OAuthVaultFormat.configAad(binding,id));
            byte[] plain=c.doFinal(encrypted);
            try{
                String secret=new String(plain,StandardCharsets.US_ASCII);
                if(!OAuthVaultFormat.validSecret(secret))throw new IllegalStateException("Invalid credential format");
                return new Config(binding,id,secret);
            }finally{Arrays.fill(plain,(byte)0);}
        }
    }
    private static SQLiteDatabase secureDb(Context context)throws Exception{
        SQLiteDatabase db=helper(context).getWritableDatabase();
        Config config=readConfig(db);
        removeRetiredKeys(config==null?null:config.binding);
        return db;
    }
    // Empty = not configured; null = failure. Plaintext is returned solely to
    // the local native OAuth worker, never exported or persisted unencrypted.
    public static synchronized String loadOAuthConfig(Context context){
        try{
            Config config=readConfig(secureDb(context));
            return config==null?"":config.binding+"\n"+config.id+"\n"+(config.secret==null?"":config.secret);
        }catch(Exception unavailable){return null;}
    }
    public static synchronized boolean saveOAuthConfig(Context context,String clientId,String secret){
        if(!OAuthVaultFormat.validId(clientId)||secret==null||(!secret.isEmpty()&&!OAuthVaultFormat.validSecret(secret)))return false;
        String binding=OAuthVaultFormat.newBinding(),configKey=alias(CONFIG_PREFIX,binding);
        boolean device=!secret.isEmpty(),committed=false,created=false;
        byte[] plain=secret.getBytes(StandardCharsets.US_ASCII);
        try{
            SQLiteDatabase db=secureDb(context);
            ContentValues row=new ContentValues();
            row.put("slot",1);row.put("binding",binding);row.put("client_id",clientId);row.put("mode",device?1:0);
            if(device){
                if(keyStore().containsAlias(configKey))return false;
                SecretKey k=key(configKey,true);created=true;
                Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
                c.init(Cipher.ENCRYPT_MODE,k);c.updateAAD(OAuthVaultFormat.configAad(binding,clientId));
                row.put("iv",c.getIV());row.put("ciphertext",c.doFinal(plain));
            }else{row.putNull("iv");row.putNull("ciphertext");}
            db.beginTransaction();
            try{
                db.delete("session",null,null);
                if(db.replaceOrThrow("owner_config",null,row)==-1)throw new IllegalStateException("Configuration write failed");
                db.setTransactionSuccessful();
            }finally{db.endTransaction();}
            committed=true;
            removeRetiredKeys(binding);
            return true;
        }catch(Exception unavailable){return false;}
        finally{
            Arrays.fill(plain,(byte)0);
            if(created&&!committed){try{removeKey(configKey);}catch(Exception ignored){}}
        }
    }
    public static synchronized boolean clearOAuthConfig(Context context){
        try{
            SQLiteDatabase db=helper(context).getWritableDatabase();
            db.beginTransaction();
            try{db.delete("session",null,null);db.delete("owner_config",null,null);db.setTransactionSuccessful();}
            finally{db.endTransaction();}
            removeRetiredKeys(null);return true;
        }catch(Exception unavailable){return false;}
    }
    private static Config currentBinding(SQLiteDatabase db,String binding)throws Exception{
        Config config=readConfig(db);
        return OAuthVaultFormat.validBinding(binding)&&config!=null&&binding.equals(config.binding)?config:null;
    }
    public static synchronized boolean saveSessionBound(Context context,String access,long expires,String binding,String scope){
        if(access==null||access.isEmpty()||access.length()>65536||access.indexOf('\n')>=0||access.indexOf('\r')>=0||
                expires<=System.currentTimeMillis()/1000L||!OAuthVaultFormat.validBinding(binding)||!OAuthVaultFormat.validScope(scope))return false;
        byte[] plain=access.getBytes(StandardCharsets.UTF_8);
        try{
            SQLiteDatabase db=secureDb(context);Config config=currentBinding(db,binding);
            if(config==null)return false;
            Cipher c=Cipher.getInstance("AES/GCM/NoPadding");c.init(Cipher.ENCRYPT_MODE,key(alias(SESSION_PREFIX,binding),true));
            c.updateAAD(OAuthVaultFormat.sessionAad(expires,binding,config.id,config.device(),scope));
            ContentValues row=new ContentValues();
            row.put("slot",1);row.put("iv",c.getIV());row.put("ciphertext",c.doFinal(plain));row.put("expires",expires);row.put("binding",binding);row.put("scope",scope);
            return db.replaceOrThrow("session",null,row)!=-1;
        }catch(Exception unavailable){return false;}
        finally{Arrays.fill(plain,(byte)0);}
    }
    public static synchronized String loadBoundSessionWithExpiry(Context context){
        try{
            SQLiteDatabase db=secureDb(context);
            try(Cursor row=db.rawQuery("SELECT iv,ciphertext,expires,binding,scope FROM session WHERE slot=1",null)){
                if(!row.moveToFirst())return "";
                long expires=row.getLong(2);String binding=row.getString(3),scope=row.getString(4);
                if(!OAuthVaultFormat.validScope(scope))return null;
                Config config=currentBinding(db,binding);if(config==null)return null;
                SecretKey k=key(alias(SESSION_PREFIX,binding),false);if(k==null)return null;
                Cipher c=Cipher.getInstance("AES/GCM/NoPadding");c.init(Cipher.DECRYPT_MODE,k,new GCMParameterSpec(128,row.getBlob(0)));
                c.updateAAD(OAuthVaultFormat.sessionAad(expires,binding,config.id,config.device(),scope));
                byte[] plain=c.doFinal(row.getBlob(1));
                try{
                    if(expires<=System.currentTimeMillis()/1000L)return "";
                    return expires+"\n"+binding+"\n"+scope+"\n"+new String(plain,StandardCharsets.UTF_8);
                }finally{Arrays.fill(plain,(byte)0);}
            }
        }catch(Exception unavailable){return null;}
    }
    public static synchronized boolean clearSession(Context context){
        try{
            SQLiteDatabase db=secureDb(context);Config config=readConfig(db);
            if(config!=null)removeKey(alias(SESSION_PREFIX,config.binding));
            db.delete("session",null,null);return true;
        }catch(Exception unavailable){return false;}
    }
    public static synchronized int getTheme(Context context) {
        try (Cursor row = helper(context).getReadableDatabase().rawQuery("SELECT value FROM settings WHERE name='theme'",null)) {
            long theme = row.moveToFirst() ? row.getLong(0) : 0L;
            return ThemeIds.normalize(theme);
        } catch (Exception unavailable) { return 0; }
    }
    public static synchronized boolean setTheme(Context context,int theme) {
        if (!ThemeIds.valid(theme)) return false;
        try {
            ContentValues row = new ContentValues(); row.put("name","theme"); row.put("value",theme);
            return helper(context).getWritableDatabase().replaceOrThrow("settings",null,row)!=-1;
        } catch (Exception unavailable) { return false; }
    }
    public static synchronized boolean getParticleBackground(Context context) {
        try (Cursor row = helper(context).getReadableDatabase().rawQuery("SELECT value FROM settings WHERE name='particle_background'",null)) {
            return !row.moveToFirst() || row.getLong(0) != 0L;
        } catch (Exception unavailable) { return true; }
    }
    public static synchronized boolean setParticleBackground(Context context,boolean enabled) {
        try {
            ContentValues row = new ContentValues(); row.put("name","particle_background"); row.put("value",enabled ? 1 : 0);
            return helper(context).getWritableDatabase().replaceOrThrow("settings",null,row)!=-1;
        } catch (Exception unavailable) { return false; }
    }
}
