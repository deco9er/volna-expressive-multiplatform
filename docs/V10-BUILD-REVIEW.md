# V10 — проверка публично безопасной сборки

V10 1.2.10: полноэкранная сфера, выбор фона и официальный автоматический checker GitHub. Все четыре прежних встроенных сторонних значения удалены из публичного исходника. Public release намеренно собран без четырех `VOLNA_AUTHORIZED_*` параметров; гостевой интерфейс работает, а вход/запросы к сервису блокируются до наличия законно разрешённой конфигурации. Не извлекайте чужие ключи и не публикуйте приватные credentials.

Проверка точного восстановленного V9 UI (не изменённых сфер/навиг./seek) Linux-native software renderer: mobile 141/141, desktop 145/145 синтетических evidence checks. Дополнительная V10 focused native updater UI проверка: mobile 17/17, desktop 16/16, реальные pointer/keyboard held-repeat/accessibility, busy/no-release states. Synthetic kernel 5/5, SQLite 8/8, Config 13/13. Изолированные проверки pinned release metadata/gate пройдены, реальных запросов к GitHub или музыкальному сервису не было. Частота 25 — лимит запросов эффекта, не фактический FPS устройства.

Публичный скан обеих source ZIP и готовых APK/ELF: 4 известных исходных значения плюс base64/hex/UTF16, 0 совпадений; проверка всех распакованных APK entries. Это targeted scan и проверка состава, не доказательство отсутствия всех возможных секретов. Закрытый Android release key хранится только у владельца, не включён в архивы.

Автоматический checker пользуется только публичным HTTPS GitHub metadata endpoint. Наличие digest в метаданных не означает проверенный скачанный файл; V10 открывает release page, не скачивает и не устанавливает автоматически. V11 verified download/OS installer отдельно. Реальный аккаунт, физическое устройство/Arch desktop compositor, реальное воспроизведение и Windows runner не проверены.


## Фактический Android APK
* V10 ARM64-v8a, versionCode10210, min26 / target35, label Volna Expressive; ID `io.github.spolzermod.yamusicrs.expressive.release`.
* APK 14,198,859 bytes, SHA256 `7f565886eca2f9a6165493a89a0eb7360338f4f3233b9f96aa5c5d85217462be`.
* Независимо сверены cert `8f7c761f18fa872a10696c72e423cbd4be970ab1c2e60576cf67cfba0fcb7f3f`, v2/v3 и v1 при minSdk21, ZIP integrity/zipalign16K, обе ARM64 ELF LOAD alignment 16KiB, NativeActivity symbols, Java DEX includes SessionStore, MediaService, SystemBars, ThemeIds and particle background get/set; no debuggable, no auto backup/device transfer. Это действительная подписанная сборка, а не только макет, но телефон физически не тестировался.
* Новый ID/подпись сохраняют установленную старую V8 рядом, не обновляют её БД. Будущие обновления V10/V11 требуют того же нового ID и ключа, возрастающий versionCode.
