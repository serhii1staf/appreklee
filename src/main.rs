//! «Голосовой повтор» — запись голоса и зацикленное проигрывание дублей.

mod audio;
mod player;
mod wav;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use player::Take;

fn main() {
    #[cfg(windows)]
    enable_utf8_console();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    println!("=== Голосовой повтор ===");
    println!("Запишите голос и проигрывайте дубли по очереди, с зацикливанием.");
    println!("Подсказка: сначала запишите дубль (пункт 1), затем запустите повтор (пункт 2).");

    let dir = PathBuf::from("dubli");
    let mut takes = load_takes(&dir);
    if !takes.is_empty() {
        println!("Найдено дублей: {}.", takes.len());
    }
    let mut interval: f64 = 1.0;

    loop {
        println!("\n--- Главное меню ---");
        println!("1. Записать новый дубль");
        println!("2. Запустить повтор (по очереди, зацикленно)");
        println!("3. Интервал повтора: {}", fmt_interval(interval));
        println!("4. Показать дубли");
        println!("5. Удалить дубль");
        println!("0. Выход");

        let choice = read_line("Ваш выбор: ");
        match choice.as_str() {
            "1" => record_take(&dir, &mut takes),
            "2" => play_all(&takes, interval),
            "3" => interval = choose_interval(interval),
            "4" => list_takes(&takes),
            "5" => delete_take(&dir, &mut takes),
            "0" => {
                println!("До свидания!");
                break;
            }
            _ => println!("Пожалуйста, введите номер пункта меню."),
        }
    }
}

fn record_take(dir: &Path, takes: &mut Vec<Take>) {
    println!("\nГоворите в микрофон.");
    let recorder = match audio::start_recording() {
        Ok(r) => r,
        Err(e) => {
            println!("Не удалось начать запись: {e}.");
            return;
        }
    };
    let _ = read_line("Нажмите Enter, чтобы остановить запись: ");
    let (samples, rate) = recorder.stop();
    if samples.is_empty() {
        println!("Запись получилась пустой, дубль не сохранён.");
        return;
    }

    let id = next_id(dir, takes);
    let duration = samples.len() as f64 / rate as f64;
    if let Err(e) = fs::create_dir_all(dir) {
        println!("⚠ Не удалось создать папку dubli: {e}");
    }
    let path = dir.join(format!("dubl_{id:03}.wav"));
    match wav::write_wav(&path, &samples, rate) {
        Ok(()) => println!("✅ Дубль {id} сохранён: {duration:.2} с."),
        Err(e) => println!("⚠ Не удалось сохранить файл ({e}), но дубль остался в памяти."),
    }
    takes.push(Take { id, samples, rate });
}

fn play_all(takes: &[Take], interval: f64) {
    if takes.is_empty() {
        println!("Нет дублей. Сначала запишите голос (пункт 1).");
        return;
    }
    let playback = match audio::start_playback(takes, interval) {
        Ok(p) => p,
        Err(e) => {
            println!("Не удалось начать воспроизведение: {e}.");
            return;
        }
    };
    println!(
        "▶ Дублей: {}, интервал: {}. Дубли идут по очереди и зацикливаются.",
        takes.len(),
        fmt_interval(interval)
    );
    let _ = read_line("Нажмите Enter, чтобы остановить: ");
    playback.stop();
    println!("⏹ Остановлено.");
}

fn list_takes(takes: &[Take]) {
    if takes.is_empty() {
        println!("Дублей пока нет.");
        return;
    }
    println!("Всего дублей: {}", takes.len());
    for (i, t) in takes.iter().enumerate() {
        let dur = t.samples.len() as f64 / t.rate as f64;
        println!("  {}. Дубль {} — {:.2} с ({} Гц)", i + 1, t.id, dur, t.rate);
    }
}

fn delete_take(dir: &Path, takes: &mut Vec<Take>) {
    if takes.is_empty() {
        println!("Удалять нечего — дублей нет.");
        return;
    }
    list_takes(takes);
    let answer = read_line("Введите номер дубля: ");
    let id: u32 = match answer.parse() {
        Ok(v) => v,
        Err(_) => {
            println!("Введите число — номер дубля из списка.");
            return;
        }
    };
    match takes.iter().position(|t| t.id == id) {
        Some(i) => {
            takes.remove(i);
            let path = dir.join(format!("dubl_{id:03}.wav"));
            if path.exists() {
                if let Err(e) = fs::remove_file(&path) {
                    println!("⚠ Файл не удалился: {e}");
                }
            }
            println!("✅ Дубль {id} удалён.");
        }
        None => println!("Дубля с номером {id} нет."),
    }
}

fn choose_interval(current: f64) -> f64 {
    println!("\nТекущий интервал: {}", fmt_interval(current));
    println!(" 1) 0 с — подряд, без пауз");
    println!(" 2) 0.5 с");
    println!(" 3) 1 с");
    println!(" 4) 2 с");
    println!(" 5) 3 с");
    println!(" 6) 5 с");
    println!(" 7) 10 с");
    println!(" 8) 15 с");
    println!(" 9) 30 с");
    println!(" 10) Свой интервал (в секундах)");
    println!(" 0) Назад");
    loop {
        let answer = read_line("Ваш выбор: ");
        let value = match answer.as_str() {
            "0" => return current,
            "1" => 0.0,
            "2" => 0.5,
            "3" => 1.0,
            "4" => 2.0,
            "5" => 3.0,
            "6" => 5.0,
            "7" => 10.0,
            "8" => 15.0,
            "9" => 30.0,
            "10" => {
                let input = read_line("Введите интервал в секундах: ");
                match input.parse::<f64>() {
                    Ok(v) if v.is_finite() && (0.0..=3600.0).contains(&v) => v,
                    _ => {
                        println!("Введите число от 0 до 3600.");
                        continue;
                    }
                }
            }
            _ => {
                println!("Введите номер из списка.");
                continue;
            }
        };
        println!("✅ Интервал: {}", fmt_interval(value));
        return value;
    }
}

fn load_takes(dir: &Path) -> Vec<Take> {
    let mut takes = Vec::new();
    if !dir.exists() {
        return takes;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return takes,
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
            Err(e) => println!("⚠ Не удалось прочитать {:?}: {e}", path),
        }
    }
    takes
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
        "0 с — подряд, без пауз".to_string()
    } else if (v - v.round()).abs() < f64::EPSILON {
        format!("{} с", v.round())
    } else {
        format!("{v} с")
    }
}

fn read_line(prompt: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) => {
            println!();
            std::process::exit(0);
        }
        Ok(_) => line.trim().to_string(),
        Err(_) => std::process::exit(0),
    }
}

fn print_help() {
    println!("Голосовой повтор (appreklee) — запись голоса и зацикленное проигрывание.");
    println!();
    println!("Использование:");
    println!("  appreklee          — запуск в интерактивном режиме");
    println!("  appreklee --help   — эта справка");
    println!();
    println!("Меню:");
    println!("  1 — записать новый дубль с микрофона");
    println!("  2 — проиграть все дубли по очереди (зацикленно)");
    println!("  3 — интервал повтора: 0, 0.5, 1, 2, 3, 5, 10, 15, 30 с или свой");
    println!("  4 — список дублей");
    println!("  5 — удалить дубль");
    println!("  0 — выход");
    println!();
    println!("Записи сохраняются в папку dubli/ рядом с программой.");
}

#[cfg(windows)]
fn enable_utf8_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleOutputCP(code_page: u32) -> i32;
    }
    unsafe {
        SetConsoleOutputCP(65001);
    }
}
