# Волна для Windows x64

Для сборки нужны Rust 1.95 или новее с целью x86_64-pc-windows-msvc, MSVC Build Tools и Windows SDK. Запустите в каталоге windows команду `cargo build --locked --profile fast --bin Volna`. Файл программы появится в `target/fast/Volna.exe`, если не задан CARGO_TARGET_DIR.

Используются общее ядро crates/core и интерфейс android/ui. Ресурсы встроены в EXE. Настройки хранятся в %LOCALAPPDATA%\VolnaExpressive. Для хранения токена используется DPAPI текущего пользователя Windows.

Команда `cargo run --profile fast --example likes` создаёт снимок интерфейса likes.png с тестовыми данными без входа в аккаунт. Для проверки длительности запустите `python ../android/tests/likes_time.py`.
