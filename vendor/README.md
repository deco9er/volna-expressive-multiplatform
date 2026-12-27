# Slint 1.19.1 с выделяемым текстом

`i-slint-core`, `i-slint-compiler` и `i-slint-renderer-skia` 1.19.1 с crates.io, подключены через `[patch.crates-io]` в `Cargo.toml` и `android/Cargo.toml`. Все отличия от оригинала — в `slint-1.19.1.patch`.

В Slint мышью выделяется только `StyledText`, но у него нет веса шрифта, многоточия и обычного клика, без которых не повторить вёрстку оригинала. Патч добавляет `StyledText`:

- `font-weight`, `letter-spacing`, `overflow`, `wrap` — как у `Text` (`wrap` по умолчанию `word-wrap`, как раньше);
- `clicked()` — клик без протяжки вне ссылки, с ним над текстом курсор-указатель;
- `has-hover`;
- некликабельный текст без протяжки пропускает движение мыши к `TouchArea` под ним, а не левые кнопки — всегда.

Компилятор неявно превращает `string` в `styled-text` как простой текст, без разметки.

В интерфейсе это компонент `Label` из `ui/widgets.slint`.

В `i-slint-renderer-skia` кадр без изменений отдаётся целиком, а не с пустой областью damage: на Wayland KWin не забирает такой буфер и не отпускает предыдущий, softbuffer ждёт его бесконечно, и окно перестаёт отвечать.

При обновлении Slint: скачать новые `i-slint-core`, `i-slint-compiler` и `i-slint-renderer-skia`, положить сюда и применить патч из этой папки:

```sh
patch -p0 < slint-1.19.1.patch
```

## Android system Back (1.19.1)
Vendored `i-slint-backend-android-activity` version 1.19.1 from the already locked crate.
Its own license files are in `i-slint-backend-android-activity/LICENSES/`.
Local changes route Android's committed Back through one app-controlled handler
instead of the focus chain and Activity.finish fallback: API 33+ uses the
standard OnBackInvokedDispatcher, legacy hardware down/up is consumed once and
repeat/focus loss is gated. The uncustomized library fallback remains for
other clients without a handler. The app installs its handler before event
loop startup. No additional backend or analytics dependency.

### V8 Android: opt-in axis dominance

Существующее GPL-licensed vendored Slint 1.19.1 дополнено единственным opt-in свойством `SwipeGestureHandler.axis-dominance` в compiler/core. Старый порог и поведение по умолчанию для всех остальных жестов сохранены. Только полноэкранный Player устанавливает 1.12: вертикально доминирующее диагональное движение остаётся прокруткой, а не перехватывается как переключение трека. Проверено нативным Slint software renderer на последовательных синтетических pointer events, без Android устройства.

## V13 focus-visible
Custom vendored compiler and core add FocusScope.has-visible-focus; see ../docs/V13-TOUCH-FOCUS.md. Real keyboard focus and accessibility remain separate from visual rings.
