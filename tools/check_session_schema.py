#!/usr/bin/env python3
"""Offline SQL regression tests extracted from the Android adapter.
No Yandex traffic, phone files or real tokens. This suite is not an AndroidKeyStore test.
Run: python3 tools/check_session_schema.py
"""
import re
import sqlite3
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
JAVA = (ROOT / 'android/java/io/github/spolzermod/yamusicrs/SessionStore.java').read_text()
RUST = (ROOT / 'android/src/lib.rs').read_text()
CONFIG = (ROOT / 'crates/core/src/config.rs').read_text()
THEME_JAVA = (ROOT / 'android/java/io/github/spolzermod/yamusicrs/ThemeIds.java').read_text()
THEME_RUST = (ROOT / 'android/src/theme_ids.rs').read_text()
STORAGE = (ROOT / 'android/src/storage.rs').read_text()
def sql(prefix):
    return next(s for s in re.findall(r'"([^"\n]+)"', JAVA) if s.startswith(prefix))
SESSION=sql('CREATE TABLE session ')
SETTINGS=sql('CREATE TABLE settings ')
FETCH=sql('SELECT iv,ciphertext,expires ')
THEME=sql('SELECT value FROM settings ')
class Tests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.path=Path(self.temp.name)/'synthetic.db'
        self.db=sqlite3.connect(self.path)
        self.db.execute(SESSION)
        self.db.execute('PRAGMA user_version=1')
        self.db.commit()
    def tearDown(self):
        self.db.close()
        self.temp.cleanup()
    def upgrade(self):
        self.db.execute(SETTINGS)
        self.db.execute('PRAGMA user_version=2')
        self.db.commit()
    def reopen(self):
        self.db.close()
        self.db=sqlite3.connect(self.path)
    def row(self):
        return self.db.execute(FETCH).fetchone()
    def test_explicit_migration_keeps_original_row_after_reopen(self):
        row=(b'fake-nonce!!', b'synthetic-ciphertext', 123)
        self.db.execute('INSERT INTO session VALUES(1,?,?,?)',row); self.db.commit()
        self.reopen(); self.upgrade(); self.reopen()
        self.assertEqual(self.row(),row)
        self.assertEqual(self.db.execute('PRAGMA user_version').fetchone(),(2,))
    def test_replacement_commits_only_one_session(self):
        self.upgrade()
        for value in (b'old-cipher', b'new-cipher'):
            self.db.execute('REPLACE INTO session VALUES(1,?,?,0)',(b'nonce',value))
        self.db.commit(); self.reopen()
        self.assertEqual(self.row(),(b'nonce',b'new-cipher',0))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO session VALUES(2,x'01',x'02',0)")
    def test_logout_keeps_theme_but_no_session_on_restart(self):
        self.upgrade()
        self.db.execute("INSERT INTO settings VALUES('theme',8)")
        self.db.execute("INSERT INTO session VALUES(1,x'01',x'02',0)")
        self.db.execute('DELETE FROM session')
        self.db.commit(); self.reopen()
        self.assertIsNone(self.row()); self.assertEqual(self.db.execute(THEME).fetchone(),(8,))
    def test_themes_0_through_10_survive_reopen_without_touching_encrypted_session(self):
        session=(b'fake-nonce!!', b'unchanged-synthetic-ciphertext', 123)
        self.db.execute('INSERT INTO session VALUES(1,?,?,?)', session)
        self.db.commit()
        self.upgrade()
        for value in range(11):
            self.db.execute("REPLACE INTO settings VALUES('theme',?)", (value,))
            self.db.commit()
            self.reopen()
            self.assertEqual(self.db.execute(THEME).fetchone(),(value,))
            self.assertEqual(self.row(),session)
            self.assertEqual(self.db.execute('PRAGMA user_version').fetchone(),(2,))
        self.assertIn('DB, null, 2',JAVA)
        self.assertIn('"volna.session.aes.v1"',JAVA)
        self.assertIn('MAX_THEME_ID = 10',THEME_JAVA)
        self.assertIn('MAX_THEME_ID: i32 = 10',THEME_RUST)
        self.assertIn('ThemeIds.normalize(theme)',JAVA)
        self.assertIn('if (!ThemeIds.valid(theme)) return false;',JAVA)
        self.assertIn('theme_ids::normalize',STORAGE)
        self.assertIn('if !theme_ids::valid(i)',STORAGE)
    def test_direct_upgrade_from_v2_keeps_existing_theme_and_session(self):
        self.upgrade()
        session=(b'nonce',b'synthetic-existing-v2',456)
        for previous in range(9):
            self.db.execute("REPLACE INTO settings VALUES('theme',?)",(previous,))
            self.db.execute("REPLACE INTO session VALUES(1,?,?,?)",session)
            self.db.commit()
            self.reopen()
            self.assertEqual(self.db.execute(THEME).fetchone(),(previous,))
            self.assertEqual(self.row(),session)
        self.assertEqual(self.db.execute('PRAGMA user_version').fetchone(),(2,))
    def test_empty_install_password_fields_and_plaintext_fallback_absent(self):
        self.upgrade(); self.assertIsNone(self.row())
        cols=[r[1] for r in self.db.execute('pragma table_info(session)')]
        self.assertEqual(cols,['slot','iv','ciphertext','expires'])
        self.assertNotIn('c.token = Some(token.access',RUST)
        self.assertIn('if !cfg!(target_os = "android") && disk.token_sealed.is_none()',CONFIG)
        self.assertNotIn('Log.',JAVA)
    def test_keystore_and_real_expiry_are_wired_not_mocked(self):
        for phrase in ('"AndroidKeyStore"', 'key(false)', 'new GCMParameterSpec(128', 'Cipher.ENCRYPT_MODE',
                       'row.put("ciphertext", c.doFinal(plain))','expires <= System.currentTimeMillis()/1000L',
                       'c.updateAAD(aad(expires))','deleteEntry(ALIAS)', 'getApplicationContext()'):
            self.assertIn(phrase,JAVA)
        self.assertIn('AUTH_GENERATION.load(Ordering::SeqCst) != generation',RUST)
        self.assertIn('storage::save(&token.access, expires)',RUST)
        self.assertIn('storage::load()',RUST)
        self.assertIn('storage::clear()',RUST)
    def test_background_choice_is_independent_and_survives_reopen(self):
        self.upgrade()
        self.db.execute("INSERT INTO settings VALUES('theme',10)")
        session=(b'nonce',b'synthetic-existing-v2',456)
        self.db.execute("INSERT INTO session VALUES(1,?,?,?)", session)
        self.db.commit()
        fetch=sql("SELECT value FROM settings WHERE name='particle_background'")
        self.assertIsNone(self.db.execute(fetch).fetchone())
        for enabled in (0,1,0):
            self.db.execute("REPLACE INTO settings VALUES('particle_background',?)",(enabled,))
            self.db.commit(); self.reopen()
            self.assertEqual(self.db.execute(fetch).fetchone(),(enabled,))
            self.assertEqual(self.db.execute(THEME).fetchone(),(10,))
            self.assertEqual(self.row(),session)
            self.assertEqual(self.db.execute('PRAGMA user_version').fetchone(),(2,))
        self.assertIn('ui.set_particle_background(storage::get_particle_background())',RUST)
        self.assertIn('ui.on_particle_background_changed',RUST)
        self.assertIn('storage::set_particle_background(enabled)',RUST)
        self.assertIn('getParticleBackground',STORAGE)
        self.assertIn('setParticleBackground',STORAGE)
if __name__ == '__main__': unittest.main(verbosity=2)
