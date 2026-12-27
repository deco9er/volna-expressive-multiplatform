from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]

class MonetLogin(unittest.TestCase):
    def setUp(self):
        ui = (ROOT / 'android/ui/app.slint').read_text(encoding='utf8')
        self.screen = ui.split('component LoginScreen inherits', 1)[1].split('component EdgeSwipeGuard', 1)[0]
        self.native = (ROOT / 'android/src/lib.rs').read_text(encoding='utf8')

    def test_device_screen(self):
        for label in ('Скопировать код и войти', 'Получить код', 'Получить новый код', 'root.open-login()', 'root.device-seconds > 0'):
            self.assertIn(label, self.screen)
        for field in ('client-secret', 'client-id', 'save-owner', 'edit-owner'):
            self.assertNotIn(field, self.screen)

    def test_open_live_code(self):
        handler = self.native.split('fn open_device_login(ui: &App) {', 1)[1].split('\n}', 1)[0]
        self.assertLess(handler.index('if device_code_live(ui)'), handler.index('sys::open_url("https://ya.ru/device")'))
        self.assertLess(handler.index('copy_device_code(ui)'), handler.index('sys::open_url'))
        self.assertIn('root.copy-code()', self.screen)
        self.assertNotIn('Prof.', self.screen)

    def test_session_and_logout(self):
        for fragment in ('if let Some(token) = cfg.token', 'auth::poll(&code.device_code)', 'c.token = Some(token.access.clone())', 'auth::revoke(&token)', 'c.forget_refresh()'):
            self.assertIn(fragment, self.native)
        self.assertNotIn('restore_owner_login', self.native)

if __name__ == '__main__':
    unittest.main()
