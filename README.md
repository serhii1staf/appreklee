# Голосовой повтор (appreklee)

Простое приложение с **нормальным окном** (не терминал) для записи голоса и
зацикленного проигрывания дублей. Windows, Linux, macOS.

Записали фразу — она повторяется каждые N секунд. Записали вторую, третью —
программа проигрывает их **по очереди** и зацикливает всю очередь.

## Скачать

Готовые сборки — на странице [Releases](https://github.com/serhii1staf/appreklee/releases):

| Файл | Система |
|------|---------|
| `appreklee-windows-x86_64.exe` | Windows 10/11 (64 бит) |
| `appreklee-linux-x86_64` | Linux (x86_64) |
| `appreklee-macos-aarch64.zip` | macOS, Apple Silicon (M1–M4) |
| `appreklee-macos-x86_64.zip` | macOS, Intel |

### Запуск

- **Windows:** скачайте `.exe` и запустите — откроется окно приложения.
- **Linux:**
  ```bash
  chmod +x appreklee-linux-x86_64
  ./appreklee-linux-x86_64
  ```
- **macOS:** распакуйте `.zip`, получите `Appreklee.app`. Приложение не
  подписано Apple, поэтому при первом запуске: правый клик → **Открыть**
  (или `xattr -d com.apple.quarantine Appreklee.app`). macOS спросит
  разрешение на микрофон — согласитесь.

## Как пользоваться

1. **● Записать** — говорите, кнопка превращается в «■ Остановить запись»
   с таймером. Нажали снова — дубль сохранён.
2. Повторите столько раз, сколько нужно — дубли появятся в списке.
3. **Интервал повтора** — 0 / 0.5 / 1 / 2 / 5 / 10 / 30 секунд или свой
   (поле с ручкой). Смысл: следующий дубль стартует через N секунд после
   начала предыдущего; если дубль короче — после него пауза, если длиннее —
   следующий начинается сразу.
4. **▶ Проигрывать** — дубли идут по очереди, после последнего снова первый.
   Под кнопкой видно, какой дубль сейчас играет. **■ Остановить** — стоп.
5. Флажок **«Не давать экрану гаснуть и компьютеру — спать»** — пока включён,
   экран не погаснет и система не уйдёт в сон (работает на Windows, macOS
   и Linux через systemd/D-Bus).

Все записи хранятся в папке `dubli/` (WAV-файлы) **рядом с программой**,
поэтому перезапуск не теряет дубли.

## Сборка из исходников

Нужен [Rust](https://rustup.rs). В Linux — ещё системные библиотеки:

```bash
# Debian/Ubuntu
sudo apt-get install libasound2-dev pkg-config \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libgl1-mesa-dev libegl1-mesa-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev

cargo test            # логика очереди/интервалов/WAV без аудио и окна
cargo build --release
./target/release/appreklee
```

Библиотеки: [`cpal`](https://github.com/RustAudio/cpal) — звук,
[`eframe`/`egui`](https://github.com/emilk/egui) — окно,
[`keepawake`](https://github.com/segevfiner/keepawake-rs) — «не давать
экрану гаснуть».

## CI и релизы

Сборка и релиз автоматизированы через GitHub Actions
(`.github/workflows/release.yml`):

- при каждом push в ветку `arena/70612555-appreklee` — тесты и сборка под
  Linux, Windows, macOS (Apple Silicon и Intel), на Linux ещё и проверка
  реального запуска окна под Xvfb;
- при push тега `v*` — те же сборки плюс автоматический релиз с готовыми
  бинарниками:

  ```bash
  git tag v0.3.0
  git push origin v0.3.0
  ```
