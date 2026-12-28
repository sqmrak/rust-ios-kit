pub fn translate(text: &str) -> &str {
    match text {
        "Select an option" => "Выбор пункта",
        "Main Menu" => "Главное меню",
        "Restore/Downgrade" => "Восстановление и откат",
        "Save SHSH Blobs" => "Сохранение SHSH",
        "App Management" => "Приложения",
        "Data Management" => "Данные и резервные копии",
        "Useful Utilities" => "Утилиты устройства",
        "Misc Utilities" => "Дополнительные утилиты",
        "Exit" => "Выход",
        "Go Back" => "Назад",
        "Yes" => "Да",
        "No" => "Нет",
        "Jailbreak Device" => "Джейлбрейк",
        "Attempt Activation" => "Попробовать активировать",
        "Sideload IPA" => "Установить IPA",
        "Pair Device" => "Выполнить сопряжение",
        "Latest iOS (Baseband Check)" => "Последняя iOS · проверка модема",
        "Enter iOS Version" => "Ввести версию iOS",
        "Select Local IPSW" => "Выбрать локальный IPSW",
        "IPSW Downloader" => "Загрузить IPSW",
        "Onboard Blobs" => "Считать SHSH с устройства",
        "Cydia Blobs" => "SHSH из Cydia",
        "Convert Raw Dump" => "Преобразовать сырой дамп",
        "Install IPA (ideviceinstaller)" => "Установить IPA через ideviceinstaller",
        "List User Apps" => "Пользовательские приложения",
        "List System Apps" => "Системные приложения",
        "List All Apps" => "Все приложения",
        "Dump App as IPA" => "Экспортировать приложение в IPA",
        "Backup" => "Создать резервную копию",
        "Restore" => "Восстановить из копии",
        "Erase All Content and Settings" => "Стереть контент и настройки",
        "Connect to SSH" => "Подключиться по SSH",
        "Mount Device" => "Смонтировать медиа устройства",
        "Mount Device (Raw File System)" => "Смонтировать файловую систему устройства",
        "Backup Encryption" => "Шифрование резервных копий",
        "Encryption On" => "Включить шифрование",
        "Encryption Off" => "Выключить шифрование",
        "Change Password" => "Изменить пароль",
        "Enter kDFU Mode" => "Перейти в kDFU",
        "Enter pwnDFU Mode" => "Перейти в pwnDFU",
        "SSH Ramdisk" => "Загрузить SSH ramdisk",
        "Clear NVRAM" => "Очистить NVRAM",
        "DFU Mode Helper" => "Помощник входа в DFU",
        "Update DateTime" => "Обновить дату и время",
        "Console" => "Консоль",
        "Export Device Info" => "Экспортировать сведения об устройстве",
        "Export Battery Info" => "Экспортировать сведения об аккумуляторе",
        "Deactivate Device" => "Деактивировать устройство",
        "Enter Recovery Mode" => "Перейти в режим восстановления",
        "Exit Recovery Mode" => "Выйти из режима восстановления",
        "Shutdown Device" => "Выключить устройство",
        "Restart Device" => "Перезагрузить устройство",
        "Get iOS Version" => "Узнать версию iOS",
        "Disable Exploit" => "Отключить эксплойт",
        "Enable Exploit" => "Включить эксплойт",
        "Install alloc8 Exploit" => "Установить эксплойт alloc8",
        "Hacktivate Device" => "Hacktivate устройства",
        "Revert Hacktivation" => "Отменить hacktivate",
        "Cydia App Install" => "Установить .deb через Cydia",
        "Multipatch Option" => "Мультипатч",
        "Keep Finder Disabled" => "Не включать Finder после выхода",
        "No device connected" => "Устройство не подключено",
        "Sorry, there is no picture of your device ;(" => "К сожалению, ваше устройство не имеет изображения ;(",
        "Previous model" => "Предыдущая модель",
        "Next model" => "Следующая модель",
        "Resize terminal" => "Увеличьте окно терминала",
        "↑↓ Navigate   Enter Select   Esc Back   F2 Language" => {
            "↑↓ Выбор   Enter Открыть   Esc Назад   F2 Язык"
        }
        "↑↓ Navigate   Enter Select   Esc Back   F2 Language   F3 Colors" => {
            "↑↓ Выбор   Enter Открыть   Esc Назад   F2 Язык   F3 Цвета"
        }
        "↑↓ Enter  Esc  F2  F3 Colors" => "↑↓ Enter  Esc  F2  F3 Цвета",
        "Colors" => "Цвета",
        "Background" => "Фон",
        "Text" => "Текст",
        "Accent" => "Акцент",
        "Selected text" => "Текст выделения",
        "Enter Apply   Esc Cancel" => "Enter Применить   Esc Отмена",
        "↑↓ Color   Enter Edit   Del Reset   Esc Back" => {
            "↑↓ Цвет   Enter Изменить   Del Сброс   Esc Назад"
        }
        "Custom" => "Вручную",
        "Auto" => "Авто",
        "↑↓ Enter  Esc  F2 Language" => "↑↓ Enter  Esc  F2 Язык",
        "Press Enter/Return to continue (or press Ctrl+C to cancel)" => {
            "Нажмите Enter для продолжения или Ctrl+C для отмены"
        }
        "Select your option:" => "Выберите пункт:",
        "Invalid option. Enter the number shown in the list." => "Введите номер пункта из списка.",
        "Enter y or n." => "Введите «да» или «нет».",
        "Select Y to continue, N to cancel" => "Продолжить?",
        "Do you want to continue?" => "Продолжить?",
        "Enter the iOS version (eg. 10.3.3): " => "Введите версию iOS, например 10.3.3: ",
        "Enter the iOS version: " => "Введите версию iOS: ",
        "Enter the path to the IPSW file: " => "Введите путь к файлу IPSW: ",
        "Enter a saved SHSH path (press Enter to look it up): " => {
            "Введите путь к SHSH или нажмите Enter для поиска: "
        }
        "Enter the raw dump path: " => "Введите путь к сырому дампу: ",
        "Enter the iOS version recorded in the dump: " => "Введите версию iOS из дампа: ",
        "Enter the build recorded in the dump: " => "Введите номер сборки из дампа: ",
        "Enter the ramdisk build ID (or press Enter for the default): " => {
            "Введите номер сборки ramdisk или нажмите Enter для выбора по умолчанию: "
        }
        "Enter the path to the IPA file: " => "Введите путь к файлу IPA: ",
        "Enter the IP address of the device: " => "Введите IP-адрес устройства: ",
        "Enter the SSH password (press Enter for alpine): " => {
            "Введите пароль SSH или нажмите Enter для пароля alpine: "
        }
        "No device mode is enabled." => "Включён режим без устройства.",
        "Finding device in Normal mode..." => "Поиск устройства в обычном режиме…",
        "Finding device in Recovery/DFU mode..." => "Поиск устройства в режиме Recovery или DFU…",
        "Manual device/ECID entry is enabled." => "Включён ручной ввод данных устройства.",
        "Enter device type (eg. iPad2,1): " => "Введите тип устройства, например iPad2,1: ",
        "Enter device model (without ap, eg. n71): " => {
            "Введите модель платы без ap, например n71: "
        }
        "Enter device ECID (must be decimal): " => "Введите ECID устройства в десятичной записи: ",
        "The ECID must be a decimal number." => "ECID должен быть десятичным числом.",
        "Enter the build ID (eg. 12H321): " => "Введите номер сборки, например 12H321: ",
        "This will deactivate the device." => "Устройство будет деактивировано.",
        "This erases all content and settings and returns the device to the setup screen." => {
            "Все данные и настройки будут удалены. Устройство вернётся к экрану настройки."
        }
        "Type \"Yes, do as I say\" to proceed: " => {
            "Для подтверждения введите «Yes, do as I say»: "
        }
        "Entering recovery mode..." => "Переход в режим восстановления…",
        "Action canceled" => "Действие отменено",
        "Target" => "Целевая прошивка",
        "Selected IPSW" => "Выбранный IPSW",
        "Erase all content and settings on the device?" => {
            "Стереть все данные и настройки устройства?"
        }
        "Just Boot" => "Просто загрузить",
        "Run uicache" => "Выполнить uicache",
        "Install udev Rules" => "Установить правила udev",
        "Dump Activation Records" => "Сохранить записи активации",
        "Dump Baseband" => "Сохранить прошивку модема",
        "(Re-)Install Dependencies" => "Установить зависимости",
        "Install TrollStore" => "Установить TrollStore",
        "Tethered Restore" => "Привязанное восстановление",
        "Try Again" => "Повторить",
        "Continue Without a Device" => "Продолжить без устройства",
        "No Device Found" => "Устройство не найдено",
        "Hold TOP and HOME buttons." => "Зажмите TOP и HOME.",
        "Release TOP button and keep holding HOME button." => "Отпустите TOP, HOME держите.",
        "Hold SIDE and HOME buttons." => "Зажмите SIDE и HOME.",
        "Release SIDE button and keep holding HOME button." => "Отпустите SIDE, HOME держите.",
        "Hold SIDE and VOL DOWN buttons." => "Зажмите SIDE и VOL DOWN.",
        "Release SIDE button and keep holding VOL DOWN button." => "Отпустите SIDE, VOL DOWN держите.",
        "Hold TOP and VOL DOWN buttons." => "Зажмите TOP и VOL DOWN.",
        "Release TOP button and keep holding VOL DOWN button." => "Отпустите TOP, VOL DOWN держите.",
        "Press the VOL UP button now." => "Нажмите VOL UP.",
        "Press the VOL DOWN button now." => "Нажмите VOL DOWN.",
        "Press and hold the SIDE button." => "Зажмите SIDE.",
        "Press and hold the TOP button." => "Зажмите TOP.",
        "Press and hold VOL DOWN and SIDE buttons." => "Зажмите VOL DOWN и SIDE.",
        "Press and hold VOL DOWN and TOP buttons." => "Зажмите VOL DOWN и TOP.",
        "Get ready to enter DFU mode. Start the countdown?" => "Приготовьтесь войти в DFU. Начать отсчёт?",
        "Start DFU mode now?" => "Войти в DFU сейчас?",
        "Failed to detect DFU mode. Would you like to retry?" => "DFU не обнаружен. Повторить?",
        "Is the device in pwned DFU mode now?" => "Устройство уже в pwned DFU?",
        "Connect the Apple TV to power and to the computer with a micro-USB cable." => "Подключите Apple TV к питанию и к компьютеру кабелем micro-USB.",
        "Hold Down and Menu until the light flashes very quickly, about 6 seconds, then release." => "Держите Down и Menu, пока индикатор не замигает быстро (около 6 секунд), и отпустите.",
        "Right away hold Play and Menu until the light flashes very quickly, then release." => "Сразу зажмите Play и Menu до быстрого мигания и отпустите.",
        "Connect the Apple TV to power and to the computer with a USB-C cable." => "Подключите Apple TV к питанию и к компьютеру кабелем USB-C.",
        "Hold Menu and Play until the light flashes rapidly, about 6 seconds, then release." => "Держите Menu и Play до быстрого мигания (около 6 секунд) и отпустите.",
        "Restore Options" => "Параметры восстановления",
        "Skip IPSW Verification" => "Не проверять IPSW",
        "Jailbreak Option" => "Джейлбрейк",
        "Verbose Boot" => "Подробная загрузка",
        "Memory Option" => "Сборка в памяти",
        "Disable Baseband Update" => "Не обновлять модем",
        "Activation Records Option" => "Записи активации",
        "Skip Blob Check" => "Не проверять SHSH",
        "Use Pwned DFU" => "Использовать pwned DFU",
        "Run this command in a terminal, then continue." => "Выполните команду в терминале и продолжите.",
        "Light or dark" => "Светлая или тёмная тема",
        "Animations" => "Анимации",
        "Log" => "Журнал",
        "Folders" => "Папки",
        "Saved files" => "Сохранённое",
        "SHSH blobs" => "SHSH блобы",
        "Images" => "Прошивки",
        "You can drop a file on the window" => "Файл можно перетащить в окно",
        "Cancel" => "Отмена",
        "Browse" => "Обзор",
        "Result" => "Результат",
        "Continue" => "Дальше",
        "Working" => "Выполняется",
        "Stop" => "Остановить",
        "Stop the running tool?" => "Остановить инструмент?",
        "Stopping during a restore can leave the device unbootable until it is restored again." => "Если прервать восстановление, устройство может не загрузиться, пока его не восстановят снова.",
        "Keep running" => "Не прерывать",
        "Something went wrong" => "Что-то пошло не так",
        "Output of the tools appears here" => "Здесь появится вывод инструментов",
        "Model" => "Модель",
        "Name" => "Название",
        "Identifier" => "Идентификатор",
        "Board" => "Плата",
        "Last iOS" => "Последняя iOS",
        "Screen" => "Экран",
        "How to enter DFU mode" => "Как войти в режим DFU",
        "s" => "с",
        "Close" => "Закрыть",
        "Clear" => "Очистить",
        "Save to file" => "Сохранить в файл",
        "Copy" => "Копировать",
        "Language" => "Язык",
        "Home button" => "С кнопкой Home",
        "No Home button" => "Без кнопки Home",
        "Latest iOS" => "Последняя iOS",
        "WARNING" => "ВНИМАНИЕ",
        "Error" => "Ошибка",
        "OK" => "ОК",
        "Normal" => "Обычный режим",
        "Recovery" => "Восстановление",
        "no device found, connect the iOS device to proceed" => "Устройство не найдено. Подключите устройство с iOS.",
        "* Make sure the device is trusted and unlocked" => "* Разблокируйте устройство и подтвердите доверие к компьютеру",
        "* On Linux check that usbmuxd is running" => "* На Linux проверьте, запущен ли usbmuxd",
        "* Try another USB port or cable, then restart the computer" => "* Попробуйте другой порт USB или кабель, затем перезагрузите компьютер",
        _ => text,
    }
}

pub const HELP: &str = "rust-ios-kit

Использование: rust-ios-kit [параметры]

Общие параметры:
    --help                    Показать справку
    --lang=<en|ru|zh>         Язык интерфейса
    --no-animation            Отключить анимацию меню
    --tui-colors=<роль=hex>   Цвета меню, через запятую
    --no-color                Отключить цвета
    --old-menu                Использовать нумерованное меню
    --no-device               Открыть меню без устройства
    --debug                   Показать команды и отладочный вывод
    --device=<type>           Указать тип устройства
    --ecid=<ecid>             Указать ECID в десятичной записи
    --model=<model>           Указать модель платы
    --entry-device            Ввести данные устройства вручную
    --dfuhelper               Открыть помощник входа в DFU
    --disable-usbmuxd         Не запускать комплектный usbmuxd на Linux
    --enable-sudoloop         Запуск утилит через sudo на Linux
    --exit-recovery           Попробовать выйти из режима восстановления
    --kdfu                    Перейти в kDFU
    --no-finder               Отключить обнаружение устройств в Finder
    --pwn                     Перевести устройство в pwnDFU
    --skip-verify             Пропустить проверку IPSW
    --sshrd                   Загрузить SSH ramdisk
    --sshrd-menu              Вернуться в меню SSH ramdisk

Для 32-битных устройств:
    --activation-records      Извлечь и добавить записи активации
    --build-id=<build>        Номер сборки для SSH ramdisk или tethered-загрузки
    --bootargs=<bootargs>     Аргументы загрузки
    --dead-bb                 Отключить обновление модема без извлечения
    --disable-actrec          Не добавлять записи активации
    --disable-bbupdate        Отключить обновление и извлечь прошивку модема
    --enable-stashing         Включить stashing Cydia
    --ipsw-hacktivate         Включить hacktivation при создании IPSW
    --ipsw-verbose            Включить подробный вывод при загрузке
    --jailbreak               Включить параметр джейлбрейка
    --just-boot               Загрузить устройство с указанным --build-id
    --multipatch              Применить патчи gas gauge и invalid ticket
    --memory                  Использовать оперативную память при создании IPSW
    --pwned-dfu               Считать устройство находящимся в pwnDFU
    --pwned-recovery          Считать устройство находящимся в pwned recovery
    --ra1n-timeout=<value>    Тайм-аут RA1N_ABORT_TIMEOUT
    --skip-first              Пропустить первый этап powdersn0w

Для 64-битных устройств с checkm8:
    --skip-blob               Передать --skip-blob в futurerestore
    --use-pwndfu              Передать --use-pwndfu в futurerestore

Пути по умолчанию:
    IPSW: <project>/<name>.ipsw
    SHSH: <project>/saved/shsh/<name>.shsh";
