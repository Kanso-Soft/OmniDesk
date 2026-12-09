use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lang {
    En = 0,
    Uk = 1,
    Ru = 2,
}

impl Lang {
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "uk" => Lang::Uk,
            "ru" => Lang::Ru,
            _ => Lang::En,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Uk => "uk",
            Lang::Ru => "ru",
        }
    }

    fn from_u8(val: u8) -> Self {
        match val {
            1 => Lang::Uk,
            2 => Lang::Ru,
            _ => Lang::En,
        }
    }
}

// Strict default: English (0). Never auto-selected from OS locale.
static CURRENT_LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn current_lang() -> Lang {
    Lang::from_u8(CURRENT_LANG.load(Ordering::Relaxed))
}

pub fn set_lang(lang: Lang) {
    CURRENT_LANG.store(lang as u8, Ordering::SeqCst);
}

pub fn tray_options(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Options...",
        Lang::Uk => "Параметри...",
        Lang::Ru => "Параметры...",
    }
}

pub fn tray_select_desktop(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Select Desktop",
        Lang::Uk => "Обрати стіл",
        Lang::Ru => "Выбрать стол",
    }
}

pub fn tray_exit(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Exit",
        Lang::Uk => "Вихід",
        Lang::Ru => "Выход",
    }
}

pub fn desktop_name(lang: Lang, id: u32) -> String {
    match lang {
        Lang::En => format!("Desktop {id}"),
        Lang::Uk => format!("Стіл {id}"),
        Lang::Ru => format!("Стол {id}"),
    }
}

pub fn err_window_sandbox_wipe(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Window mode uses shared AppData — clearing isolated storage is not required.",
        Lang::Uk => "Віконний режим використовує спільну AppData — очищення ізольованого сховища не потрібне.",
        Lang::Ru => "Оконный режим использует общую AppData — очистка изолированного хранилища не требуется.",
    }
}

pub fn err_desktop_not_found(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Desktop not found",
        Lang::Uk => "Стіл не знайдено",
        Lang::Ru => "Стол не найден",
    }
}

pub fn err_invalid_desktop_id(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Invalid desktop number (1-10)",
        Lang::Uk => "Неприпустимий номер стола (1-10)",
        Lang::Ru => "Недопустимый номер стола (1-10)",
    }
}

pub fn err_manager_not_initialized(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Manager is not initialized",
        Lang::Uk => "Менеджер не ініціалізовано",
        Lang::Ru => "Менеджер не инициализирован",
    }
}

pub fn err_cannot_delete_primary(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "The primary desktop cannot be deleted",
        Lang::Uk => "Основний робочий стіл не можна видалити",
        Lang::Ru => "Основной рабочий стол нельзя удалить",
    }
}

pub fn err_create_desktop(lang: Lang, id: u32, err: &dyn std::fmt::Debug) -> String {
    match lang {
        Lang::En => format!("Failed to create desktop {id}: {err:?}"),
        Lang::Uk => format!("Не вдалося створити робочий стіл {id}: {err:?}"),
        Lang::Ru => format!("Не удалось создать рабочий стол {id}: {err:?}"),
    }
}

pub fn err_switch_desktop(lang: Lang, err: &dyn std::fmt::Debug) -> String {
    match lang {
        Lang::En => format!("Switch error: {err:?}"),
        Lang::Uk => format!("Помилка перемикання: {err:?}"),
        Lang::Ru => format!("Ошибка переключения: {err:?}"),
    }
}

pub fn err_open_desktop(lang: Lang, id: u32, err: &dyn std::fmt::Debug) -> String {
    match lang {
        Lang::En => format!("Failed to open desktop {id}: {err:?}"),
        Lang::Uk => format!("Не вдалося відкрити стіл {id}: {err:?}"),
        Lang::Ru => format!("Не удалось открыть стол {id}: {err:?}"),
    }
}

pub fn err_sandbox_path(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Failed to resolve sandbox path",
        Lang::Uk => "Не вдалося визначити шлях до пісочниці",
        Lang::Ru => "Не удалось определить путь к песочнице",
    }
}

pub fn err_sandbox_dir(lang: Lang, dir_name: &str, err: &std::io::Error) -> String {
    match lang {
        Lang::En => format!("Failed to create {dir_name}: {err}"),
        Lang::Uk => format!("Не вдалося створити {dir_name}: {err}"),
        Lang::Ru => format!("Не удалось создать {dir_name}: {err}"),
    }
}

pub fn no_open_windows(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "No open windows\0",
        Lang::Uk => "Немає відкритих вікон\0",
        Lang::Ru => "Нет открытых окон\0",
    }
}

pub fn layout_label(lang: Lang, primary_lang_id: u16) -> &'static str {
    match primary_lang_id {
        0x19 => match lang {
            Lang::En => "RUS",
            Lang::Uk => "РОС",
            Lang::Ru => "РУС",
        },
        0x09 => "ENG",
        0x22 => match lang {
            Lang::En => "UKR",
            Lang::Uk | Lang::Ru => "УКР",
        },
        0x23 => match lang {
            Lang::En => "BEL",
            Lang::Uk => "БІЛ",
            Lang::Ru => "БЕЛ",
        },
        0x2B => "ARM",
        0x2C => "AZE",
        0x37 => "GEO",
        0x3F => "KAZ",
        0x07 => "DEU",
        0x0C => "FRA",
        0x0A => "ESP",
        0x10 => "ITA",
        0x11 => "JPN",
        0x12 => "KOR",
        0x04 => "ZHO",
        0x15 => "POL",
        0x18 => "ROM",
        0x1F => "TUR",
        _ => "ENG",
    }
}

#[allow(dead_code)]
pub fn companion_layout_label(lang: Lang, primary_lang_id: u16) -> &'static str {
    match primary_lang_id {
        0x19 => match lang {
            Lang::En => "RUS",
            Lang::Uk => "РОС",
            Lang::Ru => "РУС",
        },
        0x09 => "ENG",
        0x22 => match lang {
            Lang::En => "UKR",
            Lang::Uk | Lang::Ru => "УКР",
        },
        _ => "??",
    }
}

#[allow(dead_code)]
pub fn wallpaper_title(lang: Lang, desk_id: u32) -> String {
    match lang {
        Lang::En => format!("OmniDesk • Desktop {desk_id}"),
        Lang::Uk => format!("OmniDesk • Робочий стіл {desk_id}"),
        Lang::Ru => format!("OmniDesk • Рабочий стол {desk_id}"),
    }
}

#[allow(dead_code)]
pub fn wallpaper_hint(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Switch: Alt + 1..4  |  Full taskbar at the bottom of the screen",
        Lang::Uk => "Перемикання: Alt + 1..4  |  Повноцінна панель завдань унизу екрана",
        Lang::Ru => "Переключение: Alt + 1..4  |  Полноценная панель задач внизу экрана",
    }
}

#[allow(dead_code)]
pub fn start_menu_explorer(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "📁 File Explorer",
        Lang::Uk => "📁 Провідник (Файли)",
        Lang::Ru => "📁 Проводник (Файлы)",
    }
}

#[allow(dead_code)]
pub fn start_menu_cmd(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "⌨️ Command Prompt (CMD)",
        Lang::Uk => "⌨️ Командний рядок (CMD)",
        Lang::Ru => "⌨️ Командная строка (CMD)",
    }
}

#[allow(dead_code)]
pub fn start_menu_ps(_lang: Lang) -> &'static str {
    "💻 Windows PowerShell"
}

#[allow(dead_code)]
pub fn start_menu_taskmgr(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "⚙️ Task Manager",
        Lang::Uk => "⚙️ Диспетчер завдань",
        Lang::Ru => "⚙️ Диспетчер задач",
    }
}

#[allow(dead_code)]
pub fn start_menu_notepad(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "📝 Text Editor",
        Lang::Uk => "📝 Текстовий редактор",
        Lang::Ru => "📝 Текстовый редактор",
    }
}

#[allow(dead_code)]
pub fn start_menu_run(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "🏃 Run command...",
        Lang::Uk => "🏃 Виконати команду...",
        Lang::Ru => "🏃 Выполнить команду...",
    }
}

#[allow(dead_code)]
pub fn start_menu_desk1(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "🖥️ Switch to Desktop 1",
        Lang::Uk => "🖥️ Перейти на Стіл 1",
        Lang::Ru => "🖥️ Перейти на Стол 1",
    }
}

#[allow(dead_code)]
pub fn start_menu_close_desk(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "✕ Close this desktop",
        Lang::Uk => "✕ Закрити цей робочий стіл",
        Lang::Ru => "✕ Закрыть этот рабочий стол",
    }
}

#[allow(dead_code)]
pub fn start_menu_brand(lang: Lang, desk_id: u32) -> String {
    match lang {
        Lang::En => format!("OmniDesk Subsystem • Desktop {desk_id}"),
        Lang::Uk => format!("OmniDesk Subsystem • Стіл {desk_id}"),
        Lang::Ru => format!("OmniDesk Subsystem • Стол {desk_id}"),
    }
}

#[allow(dead_code)]
pub fn taskbar_tasks(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "⚙️ Tasks",
        Lang::Uk => "⚙️ Задачі",
        Lang::Ru => "⚙️ Задачи",
    }
}

#[allow(dead_code)]
pub fn taskbar_notepad(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "📝 Notes",
        Lang::Uk | Lang::Ru => "📝 Блокнот",
    }
}

#[allow(dead_code)]
pub fn taskbar_files(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "📁 Files",
        Lang::Uk => "📁 Файли",
        Lang::Ru => "📁 Файлы",
    }
}

#[allow(dead_code)]
pub fn taskbar_run(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "🏃 Run",
        Lang::Uk | Lang::Ru => "🏃 Запуск",
    }
}

#[allow(dead_code)]
pub fn taskbar_empty(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "No active windows • Launch apps using the buttons on the left",
        Lang::Uk => "Немає активних вікон • Запустіть програми кнопками ліворуч",
        Lang::Ru => "Нет активных окон • Запустите приложения кнопками слева",
    }
}

#[allow(dead_code)]
pub fn run_dialog_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Run\0",
        Lang::Uk => "Запуск програми\0",
        Lang::Ru => "Запуск программы\0",
    }
}

#[allow(dead_code)]
pub fn run_dialog_desc(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Type the name of a program, folder, document, or Internet resource, and Windows will open it for you.\0",
        Lang::Uk => "Введіть ім'я програми, папки, документа або ресурсу Інтернету, і Windows відкриє їх.\0",
        Lang::Ru => "Введите имя программы, папки, документа или ресурса Интернета, и Windows откроет их.\0",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_lang_is_strictly_en() {
        assert_eq!(Lang::from_code(""), Lang::En);
        assert_eq!(Lang::from_code("fr"), Lang::En);
        assert_eq!(Lang::from_code("en-US"), Lang::En);
        assert_eq!(Lang::from_code("uk"), Lang::Uk);
        assert_eq!(Lang::from_code("RU"), Lang::Ru);
    }

    #[test]
    fn no_cyrillic_in_en_translations() {
        let en_strings = [
            tray_options(Lang::En),
            tray_select_desktop(Lang::En),
            tray_exit(Lang::En),
            err_window_sandbox_wipe(Lang::En),
            err_desktop_not_found(Lang::En),
            err_invalid_desktop_id(Lang::En),
            err_manager_not_initialized(Lang::En),
            err_cannot_delete_primary(Lang::En),
            err_sandbox_path(Lang::En),
            no_open_windows(Lang::En),
            layout_label(Lang::En, 0x19),
            layout_label(Lang::En, 0x22),
            layout_label(Lang::En, 0x23),
            companion_layout_label(Lang::En, 0x19),
            companion_layout_label(Lang::En, 0x22),
            wallpaper_hint(Lang::En),
            start_menu_explorer(Lang::En),
            start_menu_cmd(Lang::En),
            start_menu_taskmgr(Lang::En),
            start_menu_notepad(Lang::En),
            start_menu_run(Lang::En),
            start_menu_desk1(Lang::En),
            start_menu_close_desk(Lang::En),
            taskbar_tasks(Lang::En),
            taskbar_notepad(Lang::En),
            taskbar_files(Lang::En),
            taskbar_run(Lang::En),
            taskbar_empty(Lang::En),
            run_dialog_title(Lang::En),
            run_dialog_desc(Lang::En),
        ];
        for s in en_strings {
            assert!(
                !s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
                "Found unexpected Cyrillic in EN string: {s}"
            );
        }
    }
}
