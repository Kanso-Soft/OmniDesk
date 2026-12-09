// OmniDesk i18n (en, uk, ru) — strict 'en' default (never auto-selected from OS/browser locale)
(function (global) {
  const LANG_STORAGE_KEY = 'omnidesk_lang';
  const SUPPORTED_LANGS = ['en', 'uk', 'ru'];

  const TRANSLATIONS = {
    en: {
      // Titlebar & controls
      'titlebar.repairExit': 'Exit + restart Audio & Explorer (fixes stuck system volume overlay)',
      'titlebar.options': 'Options',
      'titlebar.minimize': 'Minimize',
      'titlebar.maximize': 'Maximize',
      'titlebar.restore': 'Restore',
      'titlebar.maxRestore': 'Maximize / Restore',
      'titlebar.close': 'Hide to tray',
      'titlebar.langLabel': 'Language',

      // Options view
      'options.sub': 'Modern Virtual Desktops for Windows 10 & 11',
      'options.desc': 'OmniDesk provides independent virtual desktops. You can quickly create and switch between them using hotkeys or the system tray icon.',
      'options.section.switching': 'Desktop switching hotkeys:',
      'options.specifier.numbers': 'Numbers (1 - 9, 0)',
      'options.specifier.functions': 'Function keys (F1 - F10)',
      'options.section.creation': 'Creating new desktops via hotkeys:',
      'options.mode.prompt': 'Ask desktop type',
      'options.mode.standard': 'Always Standard',
      'options.mode.sandbox': 'Full Sandbox',
      'options.mode.sandboxWindow': 'Window Sandbox',
      'options.section.taskbar': 'Taskbar visibility toggle:',
      'options.taskbar.enable': 'Enable toggle',
      'options.hotkey.recordTitle': 'Click to change shortcut',
      'options.hotkey.resetTitle': 'Reset to default',
      'options.taskbar.hint': 'Click the button and press any shortcut (e.g. <kbd>Ctrl+Alt+B</kbd> or <kbd>Alt+Z</kbd>)',
      'options.section.summon': 'Quick summon OmniDesk (Peek & Return):',
      'options.summon.enable': 'Summon window from any desktop',
      'options.summon.hint': 'Opens the control window from any desktop. Pressing again or <kbd>Esc</kbd> returns you back.',
      'options.autostart': 'Launch automatically when Windows starts',
      'options.save': 'OK',
      'options.cancel': 'Cancel',

      // Create desktop modal
      'modal.create.title': 'Creating Desktop {id}',
      'modal.create.close': 'Close (Esc)',
      'modal.create.subStep1': 'Choose an isolation mode for the new desktop:',
      'modal.create.subStep2': 'Choose Sandbox type: full isolation or windows only:',
      'modal.create.standardName': 'Standard <span class="hotkey-pill">Enter</span>',
      'modal.create.standardDesc': 'Shared system, shared files, and standard app launches.',
      'modal.create.sandboxName': '🛡️ Sandbox <span class="hotkey-pill purple">S</span>',
      'modal.create.sandboxDesc': 'Sandbox: choose an isolated (Clean Room) or window-only environment.',
      'modal.create.sbIsolatedName': '🛡️ Full Sandbox <span class="hotkey-pill purple">1</span>',
      'modal.create.sbIsolatedDesc': 'Clean Room: separate AppData, caches, Temp, and clean browsers. For parallel accounts.',
      'modal.create.sbWindowName': '🪟 Window Sandbox <span class="hotkey-pill blue">2</span>',
      'modal.create.sbWindowDesc': 'Isolates windows and desktop only. AppData, profiles, bookmarks, and documents remain system (Main).',
      'modal.create.remember': 'Remember choice as default',
      'modal.create.back': '← Back',
      'modal.create.cancel': 'Cancel',

      // Native virtual desktops modal
      'modal.vdesks.title': 'Windows Virtual Desktops',
      'modal.vdesks.body':
        'Active Windows virtual desktops were detected on your system.<br><br>' +
        'OmniDesk creates isolated kernel hardware desktops (<strong>HDESK</strong>). Running Windows virtual desktops at the same time may hide windows and cause Explorer conflicts.<br><br>' +
        '<div class="vdesks-guide-box">' +
        '<div class="vdesks-guide-title">How to close manually:</div>' +
        '<ol class="vdesks-guide-list">' +
        '<li>Click <strong>"Close OmniDesk"</strong> below — the app will exit and restart Explorer via PowerShell.</li>' +
        '<li>After Explorer restarts, press <kbd class="vdesks-kbd">Win + Tab</kbd> on your keyboard.</li>' +
        '<li>Hover over extra desktops and click <strong>✕ (Close)</strong> until only <strong>"Desktop 1"</strong> remains (all windows will move to it).</li>' +
        '<li>Launch OmniDesk again.</li>' +
        '</ol>' +
        '</div>' +
        'Or close them right now in one click:',
      'modal.vdesks.exitTitle': 'Exit OmniDesk and restart Explorer via PowerShell',
      'modal.vdesks.exit': 'Close OmniDesk',
      'modal.vdesks.autocloseTitle': 'Automatically collapse extra Windows desktops into Desktop 1',
      'modal.vdesks.autoclose': 'Close Automatically',
      'modal.vdesks.exiting': 'Restarting & exiting...',
      'modal.vdesks.closing': 'Closing...',

      // Desktop switcher cards
      'desk.name': 'Desktop {id}',
      'desk.active': 'Active',
      'desk.closeTitle': 'Close desktop',
      'desk.badge.windowTitle': 'Window isolation: separate desktop and windows, system AppData (Main)',
      'desk.badge.windowLabel': '🪟 Window',
      'desk.badge.sandboxTitle': 'Full isolation (Clean Room): separate AppData, caches, and settings',
      'desk.badge.sandboxLabel': '🛡️ Sandbox',
      'desk.wipeTitle': 'Clear isolated sandbox cache and data',
      'desk.session.restoreTitle': 'Restore windows ({count})',
      'desk.session.overwriteTitle': 'Overwrite open windows',
      'desk.session.clearTitle': 'Clear session',
      'desk.session.saveTitle': 'Save open desktop windows',
      'desk.session.save': 'Save',
      'desk.addTitle': 'Create Desktop {id} ({hotkey})',
      'desk.addLabel': 'Create Desktop {id}',

      // Recorder & Toasts
      'recorder.press': 'Press shortcut...',
      'recorder.release': '{chord} (release)',
      'toast.createdStandard': 'Desktop {id} created',
      'toast.createdWindowSandbox': '🪟 Window Sandbox Desktop {id} created (Main AppData)',
      'toast.createdFullSandbox': '🛡️ Full Sandbox Desktop {id} created',
      'toast.vdesksClosed': 'Extra Windows desktops closed',
      'toast.vdesksFailed': 'Could not automatically close all desktops. Use Win + Tab.',
      'toast.vdesksError': 'Error closing desktops: {err}',
      'toast.resetHotkey': 'Reset: {hotkey}',
      'toast.deskClosed': 'Desktop {id} closed',
      'toast.sessionSaved': 'Saved windows: {count} on Desktop {id}',
      'toast.sessionSavedEmpty': 'Desktop {id} saved (open windows: 0)',
      'toast.sessionRestored': 'Launched windows: {count} on Desktop {id}',
      'toast.sessionCleared': 'Desktop {id} session cleared',
      'toast.sandboxWiped': 'Desktop {id} sandbox cleared',
      'toast.optionsSaved': 'Settings saved',
      'toast.restartingExit': 'Restarting services & exiting...',
      'toast.error': 'Error: {err}',
      'toast.recordingCancelled': 'Recording cancelled',
      'toast.recordingInvalid': 'Use a shortcut with Ctrl, Alt, or Win, or an F1-F12 key',
      'toast.hotkeySet': 'Hotkey: {hotkey}',
    },

    uk: {
      'titlebar.repairExit': 'Вихід + рестарт аудіо та Провідника (усуває зависання системного оверлею гучності)',
      'titlebar.options': 'Параметри',
      'titlebar.minimize': 'Згорнути',
      'titlebar.maximize': 'Розгорнути',
      'titlebar.restore': 'Відновити',
      'titlebar.maxRestore': 'Розгорнути / Відновити',
      'titlebar.close': 'Згорнути у трей',
      'titlebar.langLabel': 'Мова',

      'options.sub': 'Сучасні віртуальні робочі столи для Windows 10 і 11',
      'options.desc': 'OmniDesk надає незалежні робочі столи. Ви можете швидко створювати їх і перемикатися за допомогою гарячих клавіш або через значок у треї.',
      'options.section.switching': 'Перемикання робочих столів:',
      'options.specifier.numbers': 'Цифри (1 - 9, 0)',
      'options.specifier.functions': 'Функціональні (F1 - F10)',
      'options.section.creation': 'Створення нових столів гарячими клавішами:',
      'options.mode.prompt': 'Запитувати тип стола',
      'options.mode.standard': 'Завжди звичайний',
      'options.mode.sandbox': 'Повний Sandbox',
      'options.mode.sandboxWindow': 'Віконний Sandbox',
      'options.section.taskbar': 'Приховування панелі завдань (Taskbar Toggle):',
      'options.taskbar.enable': 'Увімкнути приховування',
      'options.hotkey.recordTitle': 'Натисніть для зміни комбінації',
      'options.hotkey.resetTitle': 'Скинути до значення за замовчуванням',
      'options.taskbar.hint': 'Натисніть на кнопку та задайте будь-яку комбінацію клавіш (наприклад: <kbd>Ctrl+Alt+B</kbd> або <kbd>Alt+Z</kbd>)',
      'options.section.summon': 'Швидкий виклик OmniDesk (Peek & Return):',
      'options.summon.enable': 'Виклик вікна з будь-якого стола',
      'options.summon.hint': 'Відкриває вікно керування з будь-якого робочого стола. Повторне натискання або <kbd>Esc</kbd> повертає назад.',
      'options.autostart': 'Запускати автоматично під час входу у Windows',
      'options.save': 'OK',
      'options.cancel': 'Скасувати',

      'modal.create.title': 'Створення Стола {id}',
      'modal.create.close': 'Закрити (Esc)',
      'modal.create.subStep1': 'Оберіть режим ізоляції для нового робочого стола:',
      'modal.create.subStep2': 'Оберіть тип Sandbox: повна ізоляція або лише вікна:',
      'modal.create.standardName': 'Стандартний <span class="hotkey-pill">Enter</span>',
      'modal.create.standardDesc': 'Єдина система, спільні файли та стандартний запуск програм.',
      'modal.create.sandboxName': '🛡️ Sandbox <span class="hotkey-pill purple">S</span>',
      'modal.create.sandboxDesc': 'Пісочниця: оберіть ізольоване середовище (Clean Room) або віконний режим.',
      'modal.create.sbIsolatedName': '🛡️ Повний Sandbox <span class="hotkey-pill purple">1</span>',
      'modal.create.sbIsolatedDesc': 'Чиста кімната: власна AppData, кеші, Temp і чисті браузери. Для паралельних акаунтів.',
      'modal.create.sbWindowName': '🪟 Віконний Sandbox <span class="hotkey-pill blue">2</span>',
      'modal.create.sbWindowDesc': 'Ізолює лише вікна та робочий стіл. AppData, профілі, закладки й документи — системні (Main).',
      'modal.create.remember': "Запам'ятати вибір за замовчуванням",
      'modal.create.back': '← Назад',
      'modal.create.cancel': 'Скасувати',

      'modal.vdesks.title': 'Віртуальні столи Windows',
      'modal.vdesks.body':
        'У системі виявлено активні віртуальні столи Windows.<br><br>' +
        'OmniDesk створює ізольовані апаратні столи ядра (<strong>HDESK</strong>). Одночасна робота зі столами Windows може призводити до приховування вікон і конфліктів Провідника.<br><br>' +
        '<div class="vdesks-guide-box">' +
        '<div class="vdesks-guide-title">Як закрити вручну:</div>' +
        '<ol class="vdesks-guide-list">' +
        '<li>Натисніть <strong>«Закрити OmniDesk»</strong> нижче — програма завершиться і перезапустить Провідник через PowerShell.</li>' +
        '<li>Після перезапуску Провідника натисніть <kbd class="vdesks-kbd">Win + Tab</kbd> на клавіатурі.</li>' +
        '<li>Наведіть курсор на зайві столи та натисніть <strong>✕ (Закрити)</strong>, доки не залишиться лише <strong>«Робочий стіл 1»</strong> (усі вікна перейдуть на нього).</li>' +
        '<li>Запустіть OmniDesk знову.</li>' +
        '</ol>' +
        '</div>' +
        'Або закрийте їх прямо зараз в один клік:',
      'modal.vdesks.exitTitle': 'Вийти з OmniDesk із перезапуском Провідника через PowerShell',
      'modal.vdesks.exit': 'Закрити OmniDesk',
      'modal.vdesks.autocloseTitle': 'Автоматично згорнути зайві столи Windows у Стіл 1',
      'modal.vdesks.autoclose': 'Закрити автоматично',
      'modal.vdesks.exiting': 'Перезапуск і вихід...',
      'modal.vdesks.closing': 'Закриття...',

      'desk.name': 'Стіл {id}',
      'desk.active': 'Активний',
      'desk.closeTitle': 'Закрити стіл',
      'desk.badge.windowTitle': 'Віконна ізоляція: окремий робочий стіл і вікна, системна AppData (Main)',
      'desk.badge.windowLabel': '🪟 Віконний',
      'desk.badge.sandboxTitle': 'Повна ізоляція (Clean Room): власна AppData, кеші та налаштування',
      'desk.badge.sandboxLabel': '🛡️ Sandbox',
      'desk.wipeTitle': 'Скинути кеш і дані ізольованої пісочниці',
      'desk.session.restoreTitle': 'Відновити вікна ({count})',
      'desk.session.overwriteTitle': 'Перезаписати відкриті вікна',
      'desk.session.clearTitle': 'Очистити сесію',
      'desk.session.saveTitle': "Запам'ятати відкриті вікна стола",
      'desk.session.save': 'Зберегти',
      'desk.addTitle': 'Створити Стіл {id} ({hotkey})',
      'desk.addLabel': 'Створити Стіл {id}',

      'recorder.press': 'Натисніть комбінацію...',
      'recorder.release': '{chord} (відпустіть)',
      'toast.createdStandard': 'Стіл {id} створено',
      'toast.createdWindowSandbox': '🪟 Віконний Sandbox Стіл {id} створено (Main AppData)',
      'toast.createdFullSandbox': '🛡️ Повний Sandbox Стіл {id} створено',
      'toast.vdesksClosed': 'Зайві столи Windows успішно закрито',
      'toast.vdesksFailed': 'Не вдалося автоматично закрити всі столи. Використайте Win + Tab.',
      'toast.vdesksError': 'Помилка під час закриття столів: {err}',
      'toast.resetHotkey': 'Скинуто: {hotkey}',
      'toast.deskClosed': 'Стіл {id} закрито',
      'toast.sessionSaved': 'Збережено вікон: {count} на Столі {id}',
      'toast.sessionSavedEmpty': 'Стіл {id} збережено (відкритих вікон: 0)',
      'toast.sessionRestored': 'Запущено вікон: {count} на Столі {id}',
      'toast.sessionCleared': 'Сесію Стола {id} очищено',
      'toast.sandboxWiped': 'Пісочницю Стола {id} очищено',
      'toast.optionsSaved': 'Параметри збережено',
      'toast.restartingExit': 'Перезапуск служб і вихід...',
      'toast.error': 'Помилка: {err}',
      'toast.recordingCancelled': 'Запис скасовано',
      'toast.recordingInvalid': 'Використовуйте комбінацію з Ctrl, Alt або Win, або клавішу F1-F12',
      'toast.hotkeySet': 'Гаряча клавіша: {hotkey}',
    },

    ru: {
      'titlebar.repairExit': 'Выход + рестарт аудио и проводника (решает зависание системного оверлея громкости)',
      'titlebar.options': 'Параметры',
      'titlebar.minimize': 'Свернуть',
      'titlebar.maximize': 'Развернуть',
      'titlebar.restore': 'Восстановить',
      'titlebar.maxRestore': 'Развернуть/Восстановить',
      'titlebar.close': 'Скрыть в трей',
      'titlebar.langLabel': 'Язык',

      'options.sub': 'Современные виртуальные рабочие столы для Windows 10 и 11',
      'options.desc': 'OmniDesk предоставляет независимые рабочие столы. Вы можете быстро создавать их и переключаться с помощью горячих клавиш или через значок в трее.',
      'options.section.switching': 'Переключение рабочих столов:',
      'options.specifier.numbers': 'Цифры (1 - 9, 0)',
      'options.specifier.functions': 'Функциональные (F1 - F10)',
      'options.section.creation': 'Создание новых столов по горячим клавишам:',
      'options.mode.prompt': 'Спрашивать тип стола',
      'options.mode.standard': 'Всегда обычный',
      'options.mode.sandbox': 'Полный Sandbox',
      'options.mode.sandboxWindow': 'Оконный Sandbox',
      'options.section.taskbar': 'Скрытие панели задач (Taskbar Toggle):',
      'options.taskbar.enable': 'Включить скрытие',
      'options.hotkey.recordTitle': 'Нажмите для смены комбинации',
      'options.hotkey.resetTitle': 'Сбросить на значение по умолчанию',
      'options.taskbar.hint': 'Кликните по кнопке и нажмите любую комбинацию клавиш (например: <kbd>Ctrl+Alt+B</kbd> или <kbd>Alt+Z</kbd>)',
      'options.section.summon': 'Быстрый вызов OmniDesk (Peek & Return):',
      'options.summon.enable': 'Вызов окна с любого стола',
      'options.summon.hint': 'Открывает окно управления с любого рабочего стола. Повторное нажатие или <kbd>Esc</kbd> возвращает обратно.',
      'options.autostart': 'Запускать автоматически при входе в Windows',
      'options.save': 'OK',
      'options.cancel': 'Отмена',

      'modal.create.title': 'Создание Стола {id}',
      'modal.create.close': 'Закрыть (Esc)',
      'modal.create.subStep1': 'Выберите режим изоляции для нового рабочего стола:',
      'modal.create.subStep2': 'Выберите тип Sandbox: полная изоляция или только окна:',
      'modal.create.standardName': 'Стандартный <span class="hotkey-pill">Enter</span>',
      'modal.create.standardDesc': 'Единая система, общие файлы и стандартный запуск приложений.',
      'modal.create.sandboxName': '🛡️ Sandbox <span class="hotkey-pill purple">S</span>',
      'modal.create.sandboxDesc': 'Песочница: выберите изолированную (Clean Room) или оконную среду.',
      'modal.create.sbIsolatedName': '🛡️ Полный Sandbox <span class="hotkey-pill purple">1</span>',
      'modal.create.sbIsolatedDesc': 'Чистая комната: своя AppData, кэши, Temp и чистые браузеры. Для параллельных аккаунтов.',
      'modal.create.sbWindowName': '🪟 Оконный Sandbox <span class="hotkey-pill blue">2</span>',
      'modal.create.sbWindowDesc': 'Изолирует только окна и рабочий стол. AppData, профили, закладки и документы — системные (Main).',
      'modal.create.remember': 'Запомнить выбор по умолчанию',
      'modal.create.back': '← Назад',
      'modal.create.cancel': 'Отмена',

      'modal.vdesks.title': 'Виртуальные столы Windows',
      'modal.vdesks.body':
        'В системе обнаружены активные виртуальные столы Windows.<br><br>' +
        'OmniDesk создает изолированные аппаратные столы ядра (<strong>HDESK</strong>). Одновременная работа со столами Windows может приводить к скрытию окон и конфликтам проводника.<br><br>' +
        '<div class="vdesks-guide-box">' +
        '<div class="vdesks-guide-title">Как закрыть вручную:</div>' +
        '<ol class="vdesks-guide-list">' +
        '<li>Нажмите <strong>«Закрыть OmniDesk»</strong> ниже — программа завершится и перезапустит Проводник через PowerShell.</li>' +
        '<li>После перезапуска Проводника нажмите <kbd class="vdesks-kbd">Win + Tab</kbd> на клавиатуре.</li>' +
        '<li>Наведите курсор на лишние столы и нажмите <strong>✕ (Закрыть)</strong>, пока не останется только <strong>«Рабочий стол 1»</strong> (все окна перейдут на него).</li>' +
        '<li>Запустите OmniDesk снова.</li>' +
        '</ol>' +
        '</div>' +
        'Либо закройте их прямо сейчас в один клик:',
      'modal.vdesks.exitTitle': 'Выйти из OmniDesk с перезапуском Проводника через PowerShell',
      'modal.vdesks.exit': 'Закрыть OmniDesk',
      'modal.vdesks.autocloseTitle': 'Автоматически схлопнуть лишние столы Windows в Стол 1',
      'modal.vdesks.autoclose': 'Закрыть автоматически',
      'modal.vdesks.exiting': 'Перезапуск и выход...',
      'modal.vdesks.closing': 'Закрытие...',

      'desk.name': 'Стол {id}',
      'desk.active': 'Активен',
      'desk.closeTitle': 'Закрыть стол',
      'desk.badge.windowTitle': 'Оконная изоляция: отдельный рабочий стол и окна, системная AppData (Main)',
      'desk.badge.windowLabel': '🪟 Оконный',
      'desk.badge.sandboxTitle': 'Полная изоляция (Clean Room): своя AppData, кэши и настройки',
      'desk.badge.sandboxLabel': '🛡️ Sandbox',
      'desk.wipeTitle': 'Сбросить кэш и данные изолированной песочницы',
      'desk.session.restoreTitle': 'Восстановить окна ({count})',
      'desk.session.overwriteTitle': 'Перезаписать открытые окна',
      'desk.session.clearTitle': 'Очистить сессию',
      'desk.session.saveTitle': 'Запомнить открытые окна стола',
      'desk.session.save': 'Запомнить',
      'desk.addTitle': 'Создать Стол {id} ({hotkey})',
      'desk.addLabel': 'Создать Стол {id}',

      'recorder.press': 'Нажмите сочетание...',
      'recorder.release': '{chord} (отпустите)',
      'toast.createdStandard': 'Стол {id} создан',
      'toast.createdWindowSandbox': '🪟 Оконный Sandbox Стол {id} создан (Main AppData)',
      'toast.createdFullSandbox': '🛡️ Полный Sandbox Стол {id} создан',
      'toast.vdesksClosed': 'Лишние столы Windows успешно закрыты',
      'toast.vdesksFailed': 'Не удалось автоматически закрыть все столы. Используйте Win + Tab.',
      'toast.vdesksError': 'Ошибка при закрытии столов: {err}',
      'toast.resetHotkey': 'Сброшено: {hotkey}',
      'toast.deskClosed': 'Стол {id} закрыт',
      'toast.sessionSaved': 'Запомнено окон: {count} на Столе {id}',
      'toast.sessionSavedEmpty': 'Стол {id} сохранен (открытых окон: 0)',
      'toast.sessionRestored': 'Запущено окон: {count} на Столе {id}',
      'toast.sessionCleared': 'Сессия Стола {id} очищена',
      'toast.sandboxWiped': 'Песочница Стола {id} очищена',
      'toast.optionsSaved': 'Параметры сохранены',
      'toast.restartingExit': 'Перезапуск служб и выход...',
      'toast.error': 'Ошибка: {err}',
      'toast.recordingCancelled': 'Запись отменена',
      'toast.recordingInvalid': 'Используйте сочетание с Ctrl, Alt или Win, либо клавишу F1-F12',
      'toast.hotkeySet': 'Горячая клавиша: {hotkey}',
    },
  };

  function normalizeLang(code) {
    if (typeof code !== 'string') return 'en';
    const norm = code.trim().toLowerCase();
    return SUPPORTED_LANGS.includes(norm) ? norm : 'en';
  }

  function getSavedLang() {
    try {
      const raw = global.localStorage ? global.localStorage.getItem(LANG_STORAGE_KEY) : null;
      return normalizeLang(raw);
    } catch (_) {
      return 'en';
    }
  }

  let currentLang = getSavedLang();

  function setStoredLang(code) {
    currentLang = normalizeLang(code);
    try {
      if (global.localStorage) {
        global.localStorage.setItem(LANG_STORAGE_KEY, currentLang);
      }
    } catch (_) {}
    return currentLang;
  }

  function getCurrentLang() {
    return currentLang;
  }

  function t(key, params) {
    const dict = TRANSLATIONS[currentLang] || TRANSLATIONS.en;
    let text = Object.prototype.hasOwnProperty.call(dict, key)
      ? dict[key]
      : (TRANSLATIONS.en[key] || key);
    if (params && typeof params === 'object') {
      for (const [k, v] of Object.entries(params)) {
        text = text.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v));
      }
    }
    return text;
  }

  function applyTranslations(doc = global.document) {
    if (!doc) return;
    doc.documentElement.lang = currentLang;

    doc.querySelectorAll('[data-i18n]').forEach((el) => {
      const key = el.getAttribute('data-i18n');
      if (key) el.textContent = t(key);
    });

    doc.querySelectorAll('[data-i18n-html]').forEach((el) => {
      const key = el.getAttribute('data-i18n-html');
      if (key) el.innerHTML = t(key);
    });

    doc.querySelectorAll('[data-i18n-title]').forEach((el) => {
      const key = el.getAttribute('data-i18n-title');
      if (key) el.title = t(key);
    });

    doc.querySelectorAll('[data-i18n-aria-label]').forEach((el) => {
      const key = el.getAttribute('data-i18n-aria-label');
      if (key) el.setAttribute('aria-label', t(key));
    });

    doc.querySelectorAll('.lang-btn[data-lang]').forEach((btn) => {
      const isSelected = btn.getAttribute('data-lang') === currentLang;
      btn.classList.toggle('active', isSelected);
      btn.setAttribute('aria-pressed', isSelected ? 'true' : 'false');
    });
  }

  global.OmniI18n = {
    LANG_STORAGE_KEY,
    SUPPORTED_LANGS,
    normalizeLang,
    getSavedLang,
    getCurrentLang,
    setStoredLang,
    t,
    applyTranslations,
  };
})(window);
