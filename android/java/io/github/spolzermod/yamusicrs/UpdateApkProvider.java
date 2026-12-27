package io.github.spolzermod.yamusicrs;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.List;

/** Only read access to a single explicit installer-granted update URI. */
public final class UpdateApkProvider extends ContentProvider {
    static boolean validDirectory(String name) { return name != null && name.matches("download-[0-9]+-[0-9]+-[0-9]+"); }
    static boolean validApk(String name) {
        return "volna-expressive-android-arm64-v8a.apk".equals(name) ||
               "volna-expressive-android-x86_64.apk".equals(name);
    }
    static File updateRoot(android.content.Context ctx) throws IOException {
        return new File(ctx.getCacheDir(), "yamusic-rs/updates").getCanonicalFile();
    }
    static boolean validFile(android.content.Context ctx, File file) throws IOException {
        File root=updateRoot(ctx);
        File f=file.getCanonicalFile();
        File d=f.getParentFile();
        return d != null && root.equals(d.getParentFile()) && validDirectory(d.getName())
            && validApk(f.getName()) && f.getName().equals(file.getName())
            && d.getName().equals(file.getParentFile().getName()) && f.isFile();
    }
    private File resolve(Uri uri) throws IOException {
        if (getContext()==null || !"content".equals(uri.getScheme()) ||
            !((getContext().getPackageName()+".updates").equals(uri.getAuthority()))) {
            throw new FileNotFoundException("Incorrect URI");
        }
        List<String> s=uri.getPathSegments();
        if(s.size()!=3 || !"release".equals(s.get(0)) || !validDirectory(s.get(1)) || !validApk(s.get(2)))
            throw new FileNotFoundException("Incorrect package path");
        File f=new File(new File(updateRoot(getContext()), s.get(1)), s.get(2)).getAbsoluteFile();
        if(!validFile(getContext(),f)) throw new FileNotFoundException("Package unavailable");
        return f;
    }
    @Override public boolean onCreate(){return true;}
    @Override public String getType(Uri uri){return "application/vnd.android.package-archive";}
    @Override public ParcelFileDescriptor openFile(Uri uri,String mode) throws FileNotFoundException {
        if(!"r".equals(mode))throw new FileNotFoundException("Read only");
        try {return ParcelFileDescriptor.open(resolve(uri),ParcelFileDescriptor.MODE_READ_ONLY);}
        catch(IOException e){throw new FileNotFoundException("Package unavailable");}
    }
    @Override public Cursor query(Uri uri,String[] projection,String selection,String[] args,String sort) {
        try {
            File f=resolve(uri);
            String[] columns=projection==null ? new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE}:projection;
            MatrixCursor c=new MatrixCursor(columns);
            Object[] row=new Object[columns.length];
            for(int i=0;i<columns.length;i++){
                if(OpenableColumns.DISPLAY_NAME.equals(columns[i]))row[i]=f.getName();
                if(OpenableColumns.SIZE.equals(columns[i]))row[i]=f.length();
            }
            c.addRow(row);return c;
        }catch(IOException e){return null;}
    }
    @Override public Uri insert(Uri uri,ContentValues values){throw new UnsupportedOperationException("Read only");}
    @Override public int update(Uri uri,ContentValues values,String selection,String[] args){throw new UnsupportedOperationException("Read only");}
    @Override public int delete(Uri uri,String selection,String[] args){throw new UnsupportedOperationException("Read only");}
}
