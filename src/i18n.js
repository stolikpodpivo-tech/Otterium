/* Otterium interface translations.
 *
 * Source strings are the Russian texts below (RU). A language file in
 * ./i18n/<code>.js registers either a full array aligned with RU, or a variant
 * of another language: { base: 'es_es', o: { 'Русская строка': 'override' } },
 * optionally with a script transform (fn). Missing entries fall back to the
 * base language, then to English, then to Russian.
 *
 * This file runs in <head>: it picks the language, then document.write()s the
 * needed language files so they are ready before the page script runs. */
(() => {
  'use strict';

  const RU = [
    /* 0 */ 'Закрыть', 'Отмена', 'Добавить', 'Удалить', 'Сохранить', 'Очистить', 'Сбросить', 'Выбрать', 'Загрузка…', 'Закладки',
    /* 10 */ 'История', 'Настройки', 'Панель', 'Скрыть панель', 'Показать панель', 'Закреплённые сайты', 'Добавить сайт', 'Закрепить', 'Обновить', 'Открыть во вкладке',
    /* 20 */ 'Вкладки', 'Новая вкладка', 'Свернуть', 'Развернуть', 'Назад', 'Вперёд', 'Остановить', 'Домой', 'Введите адрес или поисковый запрос', 'Адресная строка',
    /* 30 */ 'Добавить в закладки', 'Удалить из закладок', 'Открыть меню', 'Меню', 'Найти на странице', 'Предыдущее', 'Следующее', 'Твой интернет. Быстро, тихо, без аккаунтов.', 'Поиск в Google или адрес', 'Поиск в Яндексе или адрес',
    /* 40 */ 'Поиск в DuckDuckGo или адрес', 'Поиск или адрес', 'Поиск', 'Быстрый доступ', 'Фон: сменить или сбросить', 'Настроить фон', 'Сменить фон…', 'Сбросить по умолчанию', 'без аккаунтов и регистрации', 'Общие',
    /* 50 */ 'Приватность', 'Внешний вид', 'О браузере', 'Восстанавливать сессию', 'Открывать вкладки, которые были открыты при закрытии браузера', 'Домашняя страница', 'Новая вкладка с поиском, обоями и быстрым доступом', 'Поисковая система', 'Яндекс', 'Свой URL',
    /* 60 */ 'Свой URL поиска', 'История посещений', 'Хранится только на этом компьютере', 'Данные сайтов', 'Cookies, кэш и локальное хранилище WebView2', 'Телеметрия и синхронизация', 'Otterium не отправляет статистику и не требует аккаунт', 'Отключено', 'Фон новой вкладки', 'Изображение, GIF или MP4. Файл остаётся локально.',
    /* 70 */ 'Тема', 'Оформление всего браузера', 'Фурри-мод', 'Два фурри поверх фона новой вкладки, свои для тёмной и светлой темы', 'Язык', 'Язык интерфейса браузера', 'Версия', 'Лёгкий браузер на Tauri v2 и системном WebView2. Без аккаунтов, регистрации и синхронизации. История хранится локально.', 'Движок', 'Платформа',
    /* 80 */ 'Аккаунты', 'Не используются', 'Реклама и телеметрия', 'Нет', 'Добавить на панель', 'или свой URL', 'Название', 'Адрес', 'Мой сайт', 'Название (будет под иконкой)',
    /* 90 */ 'Например, YouTube', 'Ссылка', 'Изменить сайт', 'Выключить звук', 'Включить звук', 'Закрыть вкладку', 'Удалено из закладок', 'Добавлено в закладки', 'Удалить «{name}» с панели?', 'Сохранить текущую страницу',
    /* 100 */ 'Нет страницы для закладки', 'Уже в закладках', 'Сохранённые', 'Закладок пока нет', 'Недавние посещения', 'История пуста', 'Удалить эту запись из истории?', 'ПКМ — изменить', 'Введите адрес сайта, например youtube.com', 'Этот сайт уже есть в быстром доступе',
    /* 110 */ 'Фон сброшен', 'Файл больше 12 МБ — выберите файл поменьше', 'Фон обновлён', 'Фон применён, но не сохранится после перезапуска', 'Не удалось прочитать файл', 'Очистить историю посещений?', 'Вся история посещений будет удалена с этого компьютера.', 'История очищена', 'Очистить данные сайтов?', 'Cookies и кэш будут удалены, из сайтов придётся выйти. Закладки, панели и фон останутся.',
    /* 120 */ 'Данные сайтов очищены', 'Введите URL', 'Сайт уже на панели', 'Добавлено на панель', 'Не удалось запустить Otterium', 'Открыть закрытую вкладку', 'Печать', 'О Otterium', 'Выход', 'Боковая панель',
    /* 130 */ 'Поиск языка', 'Ничего не найдено', 'Поддержите нас', 'Поддержать Otterium на DonationAlerts', 'Добро пожаловать в Otterium!', 'Привет! Я выдра-проводник. Покажу, что тут где — это займёт полминуты.', 'Начать', 'Пропустить', 'Далее', 'Готово',
    /* 140 */ 'Вкладки и адресная строка', 'Пишите адрес или запрос — Otterium сам поймёт, что открыть. Ctrl+T — новая вкладка.', 'Закладки, история и ваши сайты — Telegram, WhatsApp, Discord — открываются сбоку и не мешают странице.', 'Нажмите «Добавить», чтобы вынести любимые сайты на новую вкладку. Правый клик — изменить.', 'Меню и настройки', 'Через «…» — всё остальное: тема, язык, фон, фурри-мод и очистка данных.', 'Всё готово!', 'Приятного сёрфинга. Обучение можно пройти ещё раз в настройках.', 'Обучение', 'Короткий тур по браузеру',
    /* 150 */ 'Показать', '{n} из {total}', 'Создатели', 'Разработчик', 'Спонсор',
    /* 155 */ 'Браузер по умолчанию', 'Открывать ссылки из других программ в Otterium', 'Сделать по умолчанию', 'Otterium — браузер по умолчанию', 'Сделать Otterium браузером по умолчанию?', 'Ссылки из Telegram, почты и других программ будут открываться в Otterium.', 'Не сейчас', 'Выберите Otterium в открывшемся окне Windows',
    /* 163 */ 'Доступна новая версия Otterium {v}', 'Обновление скачается и установится само, браузер перезапустится.', 'Скачиваю обновление…',
    /* 166 */ 'Пароли', 'Предлагать сохранять пароли', 'Otterium спросит, сохранить ли пароль, и подставит его при следующем входе', 'Импорт из другого браузера', 'Файл CSV из Chrome, Edge, Яндекса, Opera, Firefox или Safari', 'Как экспортировать пароли', '— Настройки → Пароли (или Менеджер паролей) → ⋮ → Экспорт паролей', '— about:logins → ⋯ → Экспорт паролей', '— Файл → Экспортировать → Пароли', 'После импорта удалите файл CSV: пароли в нём не зашифрованы.', 'Импорт', 'Сохранённые пароли', 'Хранятся только на этом компьютере и зашифрованы Windows', 'Добавить пароль', 'Удалить все', 'Сайт', 'Логин', 'Пароль', 'Поиск по паролям', 'Паролей пока нет', 'без логина', 'Показать пароль', 'Скрыть пароль', 'Копировать пароль', 'Пароль скопирован', 'Удалить пароль для {site}?', 'Сохранить пароль для {site}?', 'Обновить пароль для {site}?', 'Никогда для этого сайта', 'Пароль сохранён', 'Пароль обновлён', 'Удалить все пароли?', 'Все сохранённые пароли будут удалены с этого компьютера.', 'Импортировано: {added}, обновлено: {updated}, пропущено: {skipped}', 'Файл слишком большой',
    /* 201 */ 'Анимации', 'Плавное появление вкладок, меню, панелей и окон',
    /* 203 */ 'Менеджер паролей', 'Открыть', 'Сохранённые пароли и импорт из других браузеров',
    /* 206 */ 'Горячие клавиши', 'Работают везде, даже в играх и когда браузер свёрнут', 'Рация (держать)', 'Микрофон вкл/выкл', 'Звук вкл/выкл', 'Пауза / играть', 'Следующий трек', 'Предыдущий трек', 'Громче', 'Тише', 'Назначить', 'Нажмите клавишу или кнопку мыши…', 'Убрать', 'Удалить с панели', 'Средняя кнопка мыши', 'Боковая кнопка мыши 1', 'Боковая кнопка мыши 2', 'Клавиша перенесена с другого действия', 'Как настроить рацию в Discord', 'В Discord: Настройки → Голос и видео → Режим ввода «Рация».', 'Нажмите «Научить Discord», затем за 4 секунды нажмите в Discord «Записать сочетание клавиш».', 'Научить Discord', 'Сейчас нажмите в Discord «Записать сочетание клавиш»', '«{name}» не открыт — откройте его на боковой панели',
    /* 230 */ 'Обновления', 'Нажмите «Проверить», чтобы узнать, есть ли новая версия', 'Проверить', 'Установить', 'Проверять обновления автоматически', 'При запуске Otterium сам проверит и предложит новую версию', 'Проверяю…', 'У вас последняя версия', 'Не удалось проверить обновления: нет связи с GitHub', 'Не удалось скачать обновление',
    /* 240 */ 'Открыть Otterium', 'Выйти из Otterium',
    /* 242 */ 'Перейти', 'Перейти на {site}', 'Показать / скрыть на панели',
    /* 245 */ 'Включить VPN', 'Вставьте ключ (vless://, vmess://, trojan://, ss://) или ссылку на подписку', 'Ключ или подписка', 'Обновить подписки', 'Отключён', 'Проверить пинг', 'Российские сайты напрямую', 'Сайты в зонах .ru, .su, .рф и российские адреса открываются без VPN', 'Через VPN идёт только браузер, остальные программы работают как обычно', 'VPN включён · {name}', 'VPN не подключился: {e}', 'Браузер перезапустится, вкладки откроются снова', 'Выключить VPN', 'Добавлено серверов: {n}', 'Добавьте ключ или подписку', 'Здесь появятся серверы из ваших ключей и подписок', 'Не подключился', 'Отключаю…', 'Переключаю сервер…', 'Подключаю…', 'Подключён', 'Подписка', 'Подписки обновлены', 'Применяю…', 'Свои ключи', 'Сервер: {name}', 'Серверов: {n}', 'Скачиваю ядро VPN (около 17 МБ)…', 'Сначала добавьте ключ или подписку', 'Удалить подписку', 'Удалить подписку «{name}» и её серверы?', 'Удалить сервер «{name}»?', 'мс', 'нет ответа',
    /* 279 */ 'Самый быстрый', 'Загружаю бесплатные серверы…', 'публичные, могут быть медленными', 'Ищу рабочий сервер…', 'Ищу самый быстрый сервер…', 'Выбран сервер: {name}', 'Бесплатные серверы {n}',
    /* 286 */ 'Меню расширения открывается во вкладке. Некоторые расширения в Otterium работают не полностью.', 'Найдите расширение в магазине и нажмите «Установить в Otterium» вверху', 'Открыть Chrome Web Store', 'Расширения', 'Расширения из Chrome Web Store', 'Ссылка на расширение', 'Ссылка на расширение из Chrome Web Store', 'Установить в Otterium', 'Установить расширение в Otterium', 'Версия {v}', 'Загружаю…', 'Расширений пока нет', 'Удалить расширение «{name}»?', 'Устанавливаю расширение…', 'Установлено: {name}',
    /* 301 */ 'Поиск по странам', 'Страна неизвестна', 'Определяю страну…',
    /* 304 */ 'Как на телефоне', 'Как на телефоне: включено', 'Громкость', 'Плеер', 'Открыть на панели', 'Перемотка', 'Закрыть плеер', 'Размер интерфейса', 'Масштаб вкладок, панелей, меню и окон браузера. Сами сайты не меняются', 'Нажмите клавишу, сочетание или кнопку мыши…',
    /* 314 */ 'Масштаб страницы. Нажмите, чтобы вернуть 100%', 'Масштаб страницы', 'Мини-плеер поверх всех окон',
    /* 317 */ 'Закреплённые расширения', 'Закрепите расширение кнопкой со скрепкой, и его значок появится рядом с адресной строкой. Некоторые расширения в Otterium работают не полностью.', 'У этого расширения нет своего окна', 'Открепить от панели', 'Закрепить на панели',
    /* 322 */ 'Поддержка', 'Бот техподдержки в Telegram', '@Otterium_Help_bot · пишите, если что-то сломалось или есть идея', 'Написать',
    /* 326 */ 'Новая вкладка справа', 'Дублировать', 'Открепить вкладку', 'Закрепить вкладку', 'Автообновление: выключить', 'Обновлять каждые…', '15 секунд', '30 секунд', '1 минута', '5 минут', '15 минут', 'Закрыть вкладки справа', 'Закрыть другие вкладки', 'Закрыть дубликаты', 'Недавно закрытые…', 'Недавно закрытые', 'Закрытых вкладок пока нет', 'Поиск по закрытым вкладкам',
  ];

  /* [code, name shown in the list, files to load (base first)] */
  const LANGS = [
    ['af_za', 'Afrikaans (Suid-Afrika)'], ['ar_sa', 'العربية (العالم العربي)'], ['ast_es', 'Asturianu (Asturies)'], ['az_az', 'Azərbaycanca (Azərbaycan)'],
    ['ba_ru', 'Башҡортса (Башҡортостан, Рәсәй)'], ['bar', 'Boarisch (Bayern)', 'de_de'], ['be_by', 'Беларуская (Беларусь)'], ['be_latn', 'Biełaruskaja (Biełaruś)', 'be_by'],
    ['bg_bg', 'Български (България)'], ['br_fr', 'Brezhoneg (Breizh)'], ['brb', 'Braobans (Braobant)', 'nl_nl'], ['bs_ba', 'Bosanski (Bosna i Hercegovina)', 'hr_hr'],
    ['ca_es', 'Català (Catalunya)'], ['cbk_zam', 'Chavacano de Zamboanga (Filipinas)', 'es_es'], ['cv_cu', 'Чӑвашла (Чӑваш Ен, Раҫҫей)'], ['cs_cz', 'Čeština (Česko)'],
    ['cy_gb', 'Cymraeg (Cymru)'], ['da_dk', 'Dansk (Danmark)'], ['de_at', 'Deitsch (Österreich)', 'de_de'], ['de_ch', 'Schwiizerdütsch (Schwiiz)', 'de_de'],
    ['de_de', 'Deutsch (Deutschland)'], ['el_gr', 'Ελληνικά (Ελλάδα)'], ['en_au', 'English (Australia)', 'en_us'], ['en_ca', 'English (Canada)', 'en_us'],
    ['en_gb', 'English (United Kingdom)', 'en_us'], ['en_nz', 'English (New Zealand)', 'en_us'], ['en_pt', 'Pirate Speak (The Seven Seas)', 'en_us'], ['en_ud', 'ɥsᴉꞁᵷuƎ (uʍoᗡ ǝpᴉsd∩)', 'en_us'],
    ['en_us', 'English (US)'], ['enp', 'Anglish (Oned Riches)', 'en_us'], ['enws', 'Shakespearean English (Kingdom of England)', 'en_us'], ['eo_uy', 'Esperanto (Esperantujo)'],
    ['es_ar', 'Español (Argentina)', 'es_es'], ['es_cl', 'Español (Chile)', 'es_es'], ['es_ec', 'Español (Ecuador)', 'es_es'], ['es_es', 'Español (España)'],
    ['es_mx', 'Español (México)', 'es_es'], ['es_uy', 'Español (Uruguay)', 'es_es'], ['es_ve', 'Español (Venezuela)', 'es_es'], ['esan', 'Andalûh (Andaluçía)', 'es_es'],
    ['et_ee', 'Eesti keel (Eesti)'], ['eu_es', 'Euskara (Euskal Herria)'], ['fa_ir', 'فارسی (ایران)'], ['fi_fi', 'Suomi (Suomi)'],
    ['fil_ph', 'Filipino (Pilipinas)', 'tl_ph'], ['fo_fo', 'Føroyskt (Føroyar)'], ['fr_ca', 'Français (Canada)', 'fr_fr'], ['fr_ch', 'Français (Suisse)', 'fr_fr'],
    ['fr_fr', 'Français (France)'], ['fra_de', 'Fränggisch (Franggn)', 'de_de'], ['fur_it', 'Furlan (Friûl)'], ['fy_nl', 'Frysk (Fryslân)'],
    ['ga_ie', 'Gaeilge (Éire)'], ['gd_gb', 'Gàidhlig (Alba)'], ['gl_es', 'Galego (Galicia / Galiza)'], ['go_fr', 'Galo (Bertègn)', 'fr_fr'],
    ['got_de', '𐌲𐌿𐍄𐍂𐌰𐌶𐌳𐌰 (𐌸𐍉 𐌰𐌹𐌽𐌰𐌼𐌿𐌽𐌳𐍉𐌽𐌰 𐍂𐌴𐌹𐌺𐌾𐌰)'], ['hal_ua', 'Галицка (Галичина, Вкраїна)', 'uk_ua'], ['haw_us', "'Ōlelo Hawai'i (Hawai'i)"], ['he_il', 'עברית (ישראל)'],
    ['hi_in', 'हिंदी (भारत)'], ['hn_no', 'Høgnorsk (Norig)', 'nn_no'], ['hr_hr', 'Hrvatski (Hrvatska)'], ['hu_hu', 'Magyar (Magyarország)'],
    ['hy_am', 'Հայերեն (Հայաստան)'], ['id_id', 'Bahasa Indonesia (Indonesia)'], ['ig_ng', 'Igbo (Naigeria)'], ['io_en', 'Ido (Idia)'],
    ['is_is', 'Íslenska (Ísland)'], ['isv', 'Medžuslovjansky (Slovjanščina)'], ['it_it', 'Italiano (Italia)'], ['ja_jp', '日本語 (日本)'],
    ['jbo_en', "la .lojban. (la jbogu'e)"], ['jv_id', 'Basa Jawa (Jawa, Indhonésiyah)'], ['ka_ge', 'ქართული (საქართველო)'], ['kk_kz', 'Қазақша (Қазақстан)'],
    ['kn_in', 'ಕನ್ನಡ (ಭಾರತ)'], ['ko_kr', '한국어 (대한민국)'], ['ksh', 'Kölsch/Ripoarisch (Rhingland)', 'de_de'], ['kw_gb', 'Kernewek (Kernow)'],
    ['ky_kg', 'Кыргызча (Кыргызстан)'], ['la_la', 'Latina (Latium)'], ['lb_lu', 'Lëtzebuergesch (Lëtzebuerg)'], ['li_li', 'Limburgs (Limburg)', 'nl_nl'],
    ['lmo', 'Lombard (Lombardia)', 'it_it'], ['lo_la', 'ລາວ (ປະເທດລາວ)'], ['lol_us', 'LOLCAT (Kingdom of Cats)', 'en_us'], ['lt_lt', 'Lietuvių (Lietuva)'],
    ['lv_lv', 'Latviešu (Latvija)'], ['lzh', '文言 (華夏)', 'zh_tw'], ['mk_mk', 'Македонски (Северна Македонија)'], ['mn_mn', 'Монгол (Монгол Улс)'],
    ['ms_my', 'Bahasa Melayu (Malaysia)'], ['mt_mt', 'Malti (Malta)'], ['nah', 'Mēxikatlahtōlli (Mēxiko)', 'es_mx'], ['nds_de', 'Plattdüütsh (Düütschland)', 'de_de'],
    ['nl_be', 'Vlaams (België)', 'nl_nl'], ['nl_nl', 'Nederlands (Nederland)'], ['nn_no', 'Norsk nynorsk (Noreg)'], ['no_no', 'Norsk bokmål (Norge)'],
    ['oc_fr', 'Occitan (Occitània)'], ['ovd', 'Övdalska (Swerre)', 'sv_se'], ['pl_pl', 'Polski (Polska)'], ['pls', 'Ngiiwa (Ndanìngà)', 'es_mx'],
    ['pt_br', 'Português (Brasil)'], ['pt_pt', 'Português (Portugal)', 'pt_br'], ['qcb_es', 'Cántabru/Montañés (Cantabria)', 'es_es'], ['qid', 'Bahasa Indonesia edjaän lama (Indonesia tempo doeloe)', 'id_id'],
    ['qya_aa', 'Quenya (Arda)'], ['ro_ro', 'Română (România)'], ['rpr', 'Русскій дореформенный (Россійская имперія)'], ['ru_ru', 'Русский (Россия)'],
    ['ry_ua', 'Руснацькый (Пудкарпатя, Украина)', 'uk_ua'], ['sah_sah', 'Сахалыы (Cаха Сирэ)'], ['se_no', 'Davvisámegiella (Sápmi)'], ['sk_sk', 'Slovenčina (Slovensko)'],
    ['sl_si', 'Slovenščina (Slovenija)'], ['so_so', 'Af-Soomaali (Soomaaliya)'], ['sq_al', 'Shqip (Shqiperia)'], ['sr_cs', 'Srpski (Srbija)', 'sr_sp'],
    ['sr_sp', 'Српски (Србија)'], ['sv_se', 'Svenska (Sverige)'], ['sxu', "Säggs'sch (Saggsn)", 'de_de'], ['szl', 'Ślōnski (Gōrny Ślōnsk)', 'pl_pl'],
    ['ta_in', 'தமிழ் (இந்தியா)'], ['th_th', 'ไทย (ประเทศไทย)'], ['tl_ph', 'Tagalog (Pilipinas)'], ['tlh_aa', "tlhIngan Hol (tlhIngan wo')"],
    ['tok', 'toki pona (ma pona)'], ['tr_tr', 'Türkçe (Türkiye)'], ['tt_ru', 'Татарча (Татарстан, Рәсәй)'], ['tzo_mx', "Bats'i k'op (Jobel)", 'es_mx'],
    ['uk_ua', 'Українська (Україна)'], ['uz_uz', "O'zbekcha (O'zbekiston)"], ['val_es', 'Català (Valencià)', 'ca_es'], ['vec_it', 'Vèneto (Veneto)', 'it_it'],
    ['vro', 'Võro (Eesti)', 'et_ee'], ['vi_vn', 'Tiếng Việt (Việt Nam)'], ['vp_vl', 'Viossa (Vilant)'], ['yi_de', 'ייִדיש (אשכנזיש יידן)'],
    ['yo_ng', 'Yorùbá (Nàìjíríà)'], ['zh_cn', '简体中文 (中国大陆)'], ['zh_hk', '繁體中文 (香港特別行政區)', 'zh_tw'], ['zh_tw', '繁體中文 (台灣)'],
    ['zlm_arab', 'بهاس ملايو (مليسيا)', 'ms_my'],
  ];
  const RU_NAMES = {"af_za": "Африкаанс", "ar_sa": "Арабский", "ast_es": "Астурийский", "az_az": "Азербайджанский", "ba_ru": "Башкирский", "bar": "Баварский", "be_by": "Белорусский", "be_latn": "Белорусский на латинке", "bg_bg": "Болгарский", "br_fr": "Бретонский", "brb": "Брабантский", "bs_ba": "Боснийский", "ca_es": "Каталанский", "cbk_zam": "Чабакано", "cv_cu": "Чувашский", "cs_cz": "Чешский", "cy_gb": "Валлийский", "da_dk": "Датский", "de_at": "Австрийский немецкий", "de_ch": "Швейцарский немецкий", "de_de": "Немецкий", "el_gr": "Греческий", "en_au": "Австралийский английский", "en_ca": "Канадский английский", "en_gb": "Британский английский", "en_nz": "Новозеландский английский", "en_pt": "Пиратский английский", "en_ud": "Перевёрнутый английский", "en_us": "Американский английский", "enp": "Англиш (без греко-латинских заимствований)", "enws": "Шекспировский английский", "eo_uy": "Эсперанто", "es_ar": "Аргентинский испанский", "es_cl": "Чилийский испанский", "es_ec": "Эквадорский испанский", "es_es": "Испанский", "es_mx": "Мексиканский испанский", "es_uy": "Уругвайский испанский", "es_ve": "Венесуэльский испанский", "esan": "Андалусский", "et_ee": "Эстонский", "eu_es": "Баскский", "fa_ir": "Персидский", "fi_fi": "Финский", "fil_ph": "Филиппинский", "fo_fo": "Фарерский", "fr_ca": "Канадский французский", "fr_ch": "Швейцарский французский", "fr_fr": "Французский", "fra_de": "Франкский", "fur_it": "Фриульский", "fy_nl": "Фризский", "ga_ie": "Ирландский", "gd_gb": "Шотландский", "gl_es": "Галисийский", "go_fr": "Галло", "got_de": "Готский", "hal_ua": "Галицкий", "haw_us": "Гавайский", "he_il": "Иврит", "hi_in": "Хинди", "hn_no": "Хёгнорск (высокий норвежский)", "hr_hr": "Хорватский", "hu_hu": "Венгерский", "hy_am": "Армянский", "id_id": "Индонезийский", "ig_ng": "Игбо", "io_en": "Идо", "is_is": "Исландский", "isv": "Межславянский", "it_it": "Итальянский", "ja_jp": "Японский", "jbo_en": "Ложбан", "jv_id": "Яванский", "ka_ge": "Грузинский", "kk_kz": "Казахский", "kn_in": "Каннада", "ko_kr": "Корейский", "ksh": "Кёльнский (рипуарский)", "kw_gb": "Корнский", "ky_kg": "Киргизский", "la_la": "Латинский", "lb_lu": "Люксембургский", "li_li": "Лимбургский", "lmo": "Ломбардский", "lo_la": "Лаосский", "lol_us": "Язык lolcat-мемов", "lt_lt": "Литовский", "lv_lv": "Латышский", "lzh": "Литературный китайский", "mk_mk": "Македонский", "mn_mn": "Монгольский", "ms_my": "Малайский", "mt_mt": "Мальтийский", "nah": "Науатль", "nds_de": "Нижненемецкий", "nl_be": "Фламандский", "nl_nl": "Нидерландский", "nn_no": "Новонорвежский", "no_no": "Норвежский", "oc_fr": "Окситанский", "ovd": "Эльвдальский", "pl_pl": "Польский", "pls": "Пополока", "pt_br": "Бразильский португальский", "pt_pt": "Португальский", "qcb_es": "Кантабрийский", "qid": "Дореформенный индонезийский", "qya_aa": "Квенья", "ro_ro": "Румынский", "rpr": "Дореформенный русский", "ru_ru": "Русский", "ry_ua": "Русинский", "sah_sah": "Якутский", "se_no": "Северносаамский", "sk_sk": "Словацкий", "sl_si": "Словенский", "so_so": "Сомалийский", "sq_al": "Албанский", "sr_cs": "Сербский на гаевице", "sr_sp": "Сербский", "sv_se": "Шведский", "sxu": "Верхнесаксонский", "szl": "Силезский", "ta_in": "Тамильский", "th_th": "Тайский", "tl_ph": "Тагальский", "tlh_aa": "Клингонский", "tok": "Токипона", "tr_tr": "Турецкий", "tt_ru": "Татарский", "tzo_mx": "Цоциль", "uk_ua": "Украинский", "uz_uz": "Узбекский", "val_es": "Валенсийский", "vec_it": "Венетский", "vro": "Вырусский", "vi_vn": "Вьетнамский", "vp_vl": "Виосса", "yi_de": "Идиш (Ашкеназское произношение)", "yo_ng": "Йоруба", "zh_cn": "Китайский упрощёнными иероглифами", "zh_hk": "Гонконгский китайский", "zh_tw": "Китайский традиционными иероглифами", "zlm_arab": "Малайский алфавитом джави"};
  const BY_CODE = new Map(LANGS.map(l => [l[0], l]));
  const RU_INDEX = new Map(RU.map((s, i) => [s, i]));
  const raw = Object.create(null);

  /* Script transforms for languages written in another alphabet of a base language. */
  const MAPS = {
    // Upside-down English.
    flip: (s) => {
      const a = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,!?\'"()[]{}<>&_;‿';
      const b = 'ɐqɔpǝɟᵷɥᴉɾʞꞁɯuodbɹsʇnʌʍxʎz∀ᗺƆᗡƎℲ⅁HIՐꞰꞀWNOԀῸᴚS⟘∩ΛMX⅄Z0⇂ᘔƐㄣϛ9ㄥ86˙\'¡¿,„)(][}{><⅋‾؛⁀';
      const m = new Map([...a].map((c, i) => [c, [...b][i]]));
      // Keep {placeholders} intact.
      return s.split(/(\{\w+\})/).map(p => /^\{\w+\}$/.test(p) ? p : [...p].map(c => m.get(c) || c).reverse().join('')).reverse().join('');
    },
    // Serbian Cyrillic -> Latin (Gaj).
    srlat: (s) => translit(s, { 'А':'A','Б':'B','В':'V','Г':'G','Д':'D','Ђ':'Đ','Е':'E','Ж':'Ž','З':'Z','И':'I','Ј':'J','К':'K','Л':'L','Љ':'Lj','М':'M','Н':'N','Њ':'Nj','О':'O','П':'P','Р':'R','С':'S','Т':'T','Ћ':'Ć','У':'U','Ф':'F','Х':'H','Ц':'C','Ч':'Č','Џ':'Dž','Ш':'Š' }),
    // Belarusian Cyrillic -> Łacinka.
    belat: (s) => translit(s, { 'А':'A','Б':'B','В':'V','Г':'H','Ґ':'G','Д':'D','Е':'Je','Ё':'Jo','Ж':'Ž','З':'Z','І':'I','Й':'J','К':'K','Л':'Ł','М':'M','Н':'N','О':'O','П':'P','Р':'R','С':'S','Т':'T','У':'U','Ў':'Ŭ','Ф':'F','Х':'Ch','Ц':'C','Ч':'Č','Ш':'Š','Ы':'Y','Ь':'´','Э':'E','Ю':'Ju','Я':'Ja','’':'j' }),
  };
  function translit(s, upper) {
    const map = new Map();
    for (const [k, v] of Object.entries(upper)) { map.set(k, v); map.set(k.toLowerCase(), v.toLowerCase()); }
    return s.split(/(\{\w+\})/).map(p => /^\{\w+\}$/.test(p) ? p : [...p].map(c => map.has(c) ? map.get(c) : c).join('')).join('');
  }

  function resolve(code, depth = 0) {
    const r = raw[code];
    if (!r || depth > 4) return null;
    if (Array.isArray(r)) return r;
    const base = (r.base && resolve(r.base, depth + 1)) || RU;
    let out = base.slice();
    if (r.o) for (const [ru, tr] of Object.entries(r.o)) { const i = RU_INDEX.get(ru); if (i != null) out[i] = tr; }
    if (r.fn && MAPS[r.fn]) out = out.map(MAPS[r.fn]);
    return out;
  }

  function pickLanguage() {
    let saved = null;
    try { saved = JSON.parse(localStorage.getItem('ot.lang')); } catch {}
    if (saved && BY_CODE.has(saved)) return saved;
    const nav = (navigator.language || 'ru-RU').toLowerCase().replace('-', '_');
    if (BY_CODE.has(nav)) return nav;
    const prefix = nav.split('_')[0];
    const hit = LANGS.find(l => l[0] === prefix || l[0].startsWith(prefix + '_'));
    return hit ? hit[0] : 'ru_ru';
  }

  const code = pickLanguage();
  let dict = null;
  const RTL = new Set(['ar_sa', 'fa_ir', 'he_il', 'yi_de', 'zlm_arab']);

  const I = window.OT_I18N = {
    code,
    langs: LANGS,
    ruNames: RU_NAMES,
    rtl: RTL.has(code),
    /** Called by the language files. */
    lang(c, data) { raw[c] = data; },
    /** Translates a Russian source string; {name} placeholders are filled from vars. */
    t(s, vars) {
      if (dict === null) dict = (code !== 'ru_ru' && (resolve(code) || resolve('en_us'))) || RU;
      const i = RU_INDEX.get(s);
      let out = (i != null && dict[i]) || (i != null && raw.en_us && raw.en_us[i]) || s;
      if (vars) out = out.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m));
      return out;
    },
    /** Translates the texts and the title / aria-label / placeholder / alt of a DOM tree. */
    translate(root) {
      if (code === 'ru_ru' || !root) return root;
      const one = (v) => {
        const m = /^(\s*[·•]?\s*)(.*?)(\s*\((?:[A-Za-z]+[+][^)]*|F\d+|Esc|Enter)\))?(\s*)$/s.exec(v);
        if (!m || !RU_INDEX.has(m[2])) return v;
        return m[1] + I.t(m[2]) + (m[3] || '') + m[4];
      };
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
      const visit = (n) => {
        if (n.nodeType === 3) { if (/[А-Яа-яЁё]/.test(n.nodeValue)) n.nodeValue = one(n.nodeValue); return; }
        if (n.tagName === 'SCRIPT' || n.tagName === 'STYLE') return;
        for (const a of ['title', 'aria-label', 'placeholder', 'alt']) {
          const v = n.getAttribute && n.getAttribute(a);
          if (v && /[А-Яа-яЁё]/.test(v)) n.setAttribute(a, one(v));
        }
        if (n.tagName === 'TEMPLATE') I.translate(n.content);
      };
      visit(root.nodeType === 11 ? { nodeType: 0 } : root);
      while (walker.nextNode()) visit(walker.currentNode);
      return root;
    },
  };

  document.documentElement.lang = code.split('_')[0];
  if (code !== 'ru_ru') {
    const files = [];
    for (let c = code; c && !files.includes(c); c = (BY_CODE.get(c) || [])[2]) files.unshift(c);
    if (!files.includes('en_us')) files.unshift('en_us');
    for (const f of files) document.write(`<script src="./i18n/${f}.js"><\/script>`);
  }
})();
