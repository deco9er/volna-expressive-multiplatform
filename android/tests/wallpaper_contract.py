#!/usr/bin/env python3
"""Offline source-wiring checks. Does not launch Android or open images/credentials."""
from pathlib import Path
from xml.etree import ElementTree as ET

root = Path(__file__).resolve().parents[1]
java = (root / 'java/io/github/spolzermod/yamusicrs/WallpaperPicker.java').read_text()
rust = (root / 'src/wallpaper.rs').read_text() + (root / 'src/wallpaper_image.rs').read_text()
prof = (root / 'src/profile.rs').read_text()
ui = (root / 'ui/profile.slint').read_text()
manifest = ET.parse(root / 'AndroidManifest.xml').getroot()
ns = '{http://schemas.android.com/apk/res/android}'
activity = next(a for a in manifest.findall('application/activity') if a.get(ns + 'name', '').endswith('.WallpaperPicker'))
checks = {
    'private activity': activity.get(ns + 'exported') == 'false',
    'SAF explicit image selection': all(x in java for x in ('ACTION_OPEN_DOCUMENT', 'CATEGORY_OPENABLE', 'setType("image/*")', 'FLAG_GRANT_READ_URI_PERMISSION')),
    'only content URI': '"content".equals(selected.getScheme())' in java,
    'no broad media permissions': not any(p.get(ns+'name', '').endswith(('READ_MEDIA_IMAGES','READ_EXTERNAL_STORAGE','MANAGE_EXTERNAL_STORAGE')) for p in manifest.findall('uses-permission')),
    'no persistent URI permission': 'takePersistableUriPermission(' not in java,
    'private canonical output': 'new File(context.getFilesDir(), "wallpaper.jpg")' in java,
    'source limit': 'MAX_INPUT_BYTES = 32L * 1024L * 1024L' in java and 'size > MAX_INPUT_BYTES' in java,
    'bounds before decode': java.index('bounds.inJustDecodeBounds = true') < java.index('BitmapFactory.decodeFile(input.getPath(), options)'),
    'image memory cap': 'MAX_DIMENSION = 1440' in java and 'options.inSampleSize *= 2' in java,
    'EXIF normalization': 'Bitmap.createBitmap(bitmap' in java and 'Bitmap.CompressFormat.JPEG' in java,
    'atomic rollback': all(x in java for x in ('file.startWrite()', 'file.finishWrite(output)', 'file.failWrite(output)')),
    'cancel checks': 'cancelled = true' in java and 'cancelled || isFinishing() || isDestroyed()' in java,
    'temp files removed': 'input.delete()' in java and 'leftover.delete()' in java,
    'reset removes all versions': all(x in java for x in ('file.delete()', '".bak"', '".new"')),
    'Android resume refresh': 'wallpaper::foreground(active);' in prof and 'if active { refresh(); }' in rust,
    'startup restore': 'wallpaper::bind(ui);' in prof and 'refresh();' in rust,
    'revision key': 'inode: m.ino()' in rust.replace('inode:m.ino()', 'inode: m.ino()') and 'mtime_nsec()' in rust,
    'async decode': 'std::thread::spawn' in rust and 'slint::invoke_from_event_loop' in rust,
    'Rust bounded decode': 'limits.max_image_width=Some(MAX_DIM)' in rust and 'take(MAX_BYTES+1)' in rust,
    'stale generation ignored': 's.borrow().generation==generation' in rust,
    'choose and reset actions reachable': 'Prof.pick-wallpaper()' in ui and 'Prof.reset-wallpaper()' in ui,
}
for label, result in checks.items():
    print(('PASS' if result else 'FAIL') + ': ' + label)
if not all(checks.values()): raise SystemExit(1)
print(f'{len(checks)}/{len(checks)} wallpaper source checks passed.')
