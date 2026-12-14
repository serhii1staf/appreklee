//! «Голосовой повтор» — запись голоса и зацикленное проигрывание дублей.
//! Настоящее окно (egui/eframe), без консоли.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod player;
mod wav;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui;
use player::Take;

const APP_NAME: &str = "Голосовой повтор";

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }
    let smoke = args.iter().any(|a| a == "--smoke");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 620.0])
            .with_min_inner_size([380.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, smoke)))),
    )
}

struct App {
    takes: Vec<Take>,
    dir: PathBuf,
    interval: f64,
    recorder: Option<audio::Recorder>,
    playback: Option<audio::Playback>,
    keep_awake: Option<keepawake::KeepAwake>,
    status: String,
    smoke: bool,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>, smoke: bool) -> Self {
        let dir = PathBuf::from("dubli");
        let (takes, warnings) = load_takes(&dir);
        let mut status = if takes.is_empty() {
            "Готово. Нажмите «Записать» и говорите.".to_string()
        } else {
            format!("Загружено дублей: {}", takes.len())
        };
        if let Some(w) = warnings.first() {
            status = format!("{status} ({w})");
        }
        Self {
            takes,
            dir,
            interval: 1.0,
            recorder: None,
            playback: None,
            keep_awake: None,
            status,
            smoke,
        }
    }

    fn start_recording(&mut self) {
        if self.playback.is_some() {
            self.stop_playback();
        }
        match audio::start_recording() {
            Ok(r) => {
                self.recorder = Some(r);
                self.status = "Идёт запись. Говорите в микрофон.".to_string();
            }
            Err(e) => self.status = format!("Не удалось начать запись: {e}"),
        }
    }

    fn stop_and_save(&mut self) {
        let Some(recorder) = self.recorder.take() else {
            return;
        };
        let (samples, rate) = recorder.stop();
        if samples.is_empty() {
            self.status = "Запись пустая, дубль не сохранён.".to_string();
            return;
        }
        let id = next_id(&self.dir, &self.takes);
        let duration = samples.len() as f64 / rate as f64;
        if let Err(e) = fs::create_dir_all(&self.dir) {
            self.status = format!("Не удалось создать папку dubli: {e}");
        }
        let path = self.dir.join(format!("dubl_{id:03}.wav"));
        match wav::write_wav(&path, &samples, rate) {
            Ok(()) => self.status = format!("Дубль {id} сохранён: {duration:.2} с."),
            Err(e) => {
                self.status = format!("Не удалось сохранить файл ({e}), но дубль остался в памяти.");
            }
        }
        self.takes.push(Take { id, samples, rate });
    }

    fn start_playback(&mut self) {
        if self.recorder.is_some() {
            self.stop_and_save();
        }
        if self.takes.is_empty() {
            self.status = "Нет дублей — сначала запишите голос.".to_string();
            return;
        }
        match audio::start_playback(&self.takes, self.interval) {
            Ok(p) => {
                self.playback = Some(p);
                self.status = format!(
                    "Воспроизведение запущено, интервал: {}.",
                    fmt_interval(self.interval)
                );
            }
            Err(e) => self.status = format!("Не удалось начать воспроизведение: {e}"),
        }
    }

    fn stop_playback(&mut self) {
        if let Some(p) = self.playback.take() {
            p.stop();
        }
        self.status = "Воспроизведение остановлено.".to_string();
    }

    fn delete_take(&mut self, id: u32) {
        if let Some(i) = self.takes.iter().position(|t| t.id == id) {
            self.takes.remove(i);
            let path = self.dir.join(format!("dubl_{id:03}.wav"));
            if path.exists() {
                if let Err(e) = fs::remove_file(&path) {
                    self.status = format!("Файл не удалился: {e}");
                }
            }
            self.status = format!("Дубль {id} удалён.");
        }
    }

    fn set_keep_awake(&mut self, on: bool) {
        if on {
            match keepawake::Builder::default()
                .display(true)
                .idle(true)
                .reason("Идёт запись или повтор голоса")
                .app_name(APP_NAME)
                .create()
            {
                Ok(handle) => {
                    self.keep_awake = Some(handle);
                    self.status = "Экран больше не будет гаснуть, компьютер не уйдёт в сон.".to_string();
                }
                Err(e) => self.status = format!("Не удалось включить режим: {e}"),
            }
        } else {
            self.keep_awake = None;
            self.status = "Обычный режим энергосбережения.".to_string();
        }
    }

    fn ui_contents(&mut self, ui: &mut egui::Ui) {
        ui.heading(APP_NAME);
        ui.separator();

        // --- Запись ---
        let recording = self.recorder.is_some();
        let rec_label = if recording {
            let secs = self.recorder.as_ref().map_or(0.0, |r| r.seconds());
            format!("■ Остановить запись ({secs:.1} с)")
        } else {
            "● Записать".to_string()
        };
        let rec_clicked = ui
            .add_sized(
                [ui.available_width(), 46.0],
                egui::Button::new(rec_label),
            )
            .clicked();
        if rec_clicked {
            if recording {
                self.stop_and_save();
            } else {
                self.start_recording();
            }
        }
        if self.recorder.is_some() {
            ui.label("Говорите в микрофон…");
        }

        // --- Дубли ---
        ui.separator();
        ui.heading("Дубли");
        if self.takes.is_empty() {
            ui.label("Пока пусто — запишите первый дубль.");
        }
        let mut to_delete: Option<u32> = None;
        for t in &self.takes {
            ui.horizontal(|ui| {
                let dur = t.samples.len() as f64 / t.rate as f64;
                ui.label(format!("Дубль {} — {:.2} с", t.id, dur));
                if ui.small_button("Удалить").clicked() {
                    to_delete = Some(t.id);
                }
            });
        }
        if let Some(id) = to_delete {
            self.delete_take(id);
        }

        // --- Интервал ---
        ui.separator();
        ui.heading("Интервал повтора");
        ui.horizontal_wrapped(|ui| {
            for (label, value) in [
                ("0", 0.0),
                ("0.5", 0.5),
                ("1", 1.0),
                ("2", 2.0),
                ("5", 5.0),
                ("10", 10.0),
                ("30", 30.0),
            ] {
                ui.selectable_value(&mut self.interval, value, label);
            }
            ui.label("сек.");
        });
        ui.horizontal(|ui| {
            ui.label("Свой интервал:");
            ui.add(
                egui::DragValue::new(&mut self.interval)
                    .range(0.0..=3600.0)
                    .speed(0.1)
                    .suffix(" с"),
            );
        });
        ui.label(format!(
            "Каждый дубль повторяется через {}.",
            fmt_interval(self.interval)
        ));

        // --- Воспроизведение ---
        ui.separator();
        let playing = self.playback.is_some();
        let play_label = if playing {
            "■ Остановить"
        } else {
            "▶ Проигрывать (по очереди, зацикленно)"
        };
        let play_clicked = ui
            .add_sized(
                [ui.available_width(), 46.0],
                egui::Button::new(play_label),
            )
            .clicked();
        if play_clicked {
            if playing {
                self.stop_playback();
            } else {
                self.start_playback();
            }
        }
        if let Some(pb) = &self.playback {
            let (cur, n) = pb.current_take();
            ui.label(format!("▶ Сейчас играет дубль {cur} из {n}"));
        }

        // --- Не давать экрану гаснуть ---
        ui.separator();
        let mut awake = self.keep_awake.is_some();
        if ui
            .checkbox(&mut awake, "Не давать экрану гаснуть и компьютеру — спать")
            .changed()
        {
            self.set_keep_awake(awake);
        }

        // --- Статус ---
        ui.separator();
        ui.label(egui::RichText::new(self.status.as_str()).weak());
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.smoke {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.ui_contents(ui);
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(r) = self.recorder.take() {
            let _ = r.stop();
        }
        if let Some(p) = self.playback.take() {
            p.stop();
        }
        self.keep_awake = None;
    }
}

// ---------- Вспомогательные ----------

fn load_takes(dir: &Path) -> (Vec<Take>, Vec<String>) {
    let mut takes = Vec::new();
    let mut warnings = Vec::new();
    if !dir.exists() {
        return (takes, warnings);
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            warnings.push(format!("не прочитана папка dubli: {e}"));
            return (takes, warnings);
        }
    };
    let mut files: Vec<(u32, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(rest) = name.strip_prefix("dubl_") {
            if let Some(num) = rest.strip_suffix(".wav") {
                if let Ok(id) = num.parse::<u32>() {
                    files.push((id, entry.path()));
                }
            }
        }
    }
    files.sort();
    for (id, path) in files {
        match wav::read_wav(&path) {
            Ok((samples, rate)) => takes.push(Take { id, samples, rate }),
            Err(e) => warnings.push(format!("не прочитан {:?}: {e}", path)),
        }
    }
    (takes, warnings)
}

fn next_id(dir: &Path, takes: &[Take]) -> u32 {
    let mut max_id = 0u32;
    for t in takes {
        max_id = max_id.max(t.id);
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix("dubl_") {
                if let Some(num) = rest.strip_suffix(".wav") {
                    if let Ok(id) = num.parse::<u32>() {
                        max_id = max_id.max(id);
                    }
                }
            }
        }
    }
    max_id + 1
}

fn fmt_interval(v: f64) -> String {
    if v == 0.0 {
        "0 с (сразу подряд)".to_string()
    } else if (v - v.round()).abs() < f64::EPSILON {
        format!("{} с", v.round())
    } else {
        format!("{v} с")
    }
}

fn print_help() {
    let text = "\
Голосовой повтор (appreklee) — запись голоса и зацикленное проигрывание дублей.

Использование:
  appreklee          — открыть окно приложения
  appreklee --help   — эта справка
  appreklee --smoke  — самопроверка запуска (для CI)

Записи сохраняются в папку dubli/ рядом с программой.
";
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}
