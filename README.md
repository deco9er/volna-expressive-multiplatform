# Волна Expressive

Клиент для Android ARM64 и Windows x64 на Rust и Slint. Форк [SpolzerMod/yamusic-rs](https://github.com/SpolzerMod/yamusic-rs). Лицензия [GPL-3.0-only](LICENSE). См. также [авторов и лицензии компонентов](THIRD_PARTY_NOTICES.md).

## Возможности

* Главная с обложкой трека и живым фоном, радио в коллекции, поиск с воспроизведением из подсказок.
* Тексты песен, очередь, эквалайзер и громкость приложения. В Windows сворачивание прячет окно в трей.
* Две светлые и две тёмные темы MD3 и Monet, отдельная тема deco9er.
* После входа приложение запрашивает последний сохранённый трек и восстанавливает его на паузе. Позиция записывается локально примерно каждые четыре секунды, при паузе и при штатном выходе с ПК. Для списка сохраняются до 100 следующих треков. Для радио сохраняется станция. Если запись недоступна, используется серверное продолжение.
* Состояние воспроизведения разделено по аккаунтам, уровень громкости хранится на устройстве. Для загрузки данных треков нужен доступ к сервису.

## Сборка

Выполняйте команды из корня репозитория в PowerShell. Нужны Rust с MSVC и Windows SDK. В этой версии проверен Rust 1.101.0. Для Android нужны JDK 21, Android SDK 35, build-tools 35.0.0, NDK 30.0.16248370, CMake 3.22.1 и цель aarch64-linux-android. Задайте JAVA_HOME и ANDROID_HOME.

Перед сборкой укажите свои параметры интеграции в переменных окружения VOLNA_OAUTH_CLIENT_ID, VOLNA_OAUTH_CLIENT_SECRET, VOLNA_MP3_SALT и VOLNA_SIGN_KEY. Используйте данные, на которые у вас есть разрешение. Они подставляются компилятором и могут быть извлечены из собранного приложения. Токены пользователей для сборки не требуются. Параметры и инструкции из старых заметок относятся к предыдущим версиям.

    cargo build --locked --manifest-path windows/Cargo.toml --profile fast --bin Volna
    ./android/build.ps1 -Abi arm64-v8a -Fast

Windows сохраняет EXE в windows/target/fast по умолчанию. Скрипт Android выводит путь к подписанному APK. Для новой установки используется свой локальный debug.keystore. Для обновления уже установленной версии нужна та же подпись. [Открытый сертификат](signing/android-public.crt) позволяет сверить подпись.

## Восстановление для владельца

В signing/volna-build.zip.fernet хранится зашифрованная резервная копия параметров интеграции и Android debug.keystore. Ключ восстановления хранится отдельно. Файл не содержит пользовательских сессий или учётных данных GitHub. Для распаковки нужны Python 3.9+ и пакет cryptography.

    python signing/restore.py ../Volna-Recovery.key ../volna-private
    $env:ANDROID_USER_HOME = (Resolve-Path ../volna-private).Path
    $build = Get-Content ../volna-private/private-build.json -Raw | ConvertFrom-Json
    foreach ($p in $build.psobject.Properties) {
        [Environment]::SetEnvironmentVariable($p.Name,$p.Value,'Process')
    }

Каталог назначения должен быть новым и находиться за пределами репозитория. Храните ключ восстановления и распакованные файлы отдельно от публичных исходников.
