//! Select the Windows display language once, independently of the keyboard
//! layout. Only the Russian primary language ID opts into Russian.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    Russian,
}
impl Language {
    pub fn from_id(lang_id: u16) -> Self {
        if lang_id & 0x03ff == 0x19 {
            Self::Russian
        } else {
            Self::English
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en-US",
            Self::Russian => "ru-RU",
        }
    }
}

#[cfg(test)]
thread_local! { static TEST_LANGUAGE: std::cell::Cell<Option<Language>> = const {std::cell::Cell::new(None)}; }
#[cfg(test)]
pub fn set_for_test(locale: Language) {
    TEST_LANGUAGE.set(Some(locale));
}
pub fn current() -> Language {
    #[cfg(test)]
    if let Some(lang) = TEST_LANGUAGE.get() {
        return lang;
    }
    static USER: std::sync::OnceLock<Language> = std::sync::OnceLock::new();
    *USER.get_or_init(|| {
        #[cfg(windows)]
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        #[cfg(not(windows))]
        let id = 0;
        Language::from_id(id)
    })
}
pub fn decimal(value: String) -> String {
    match current() {
        Language::Russian => value.replace('.', ","),
        Language::English => value,
    }
}
macro_rules! strings {
    ($($key:ident => ($en:literal,$ru:literal),)*)=>{
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Text { $($key,)* }
        impl Text {
            pub fn get(self)->&'static str {self.in_language(current())}
            pub fn in_language(self,l:Language)->&'static str{
                match self { $(Self::$key=>if l==Language::Russian{$ru}else{$en},)* }
            }
            #[cfg(test)]
            const ALL:&'static [Self] = &[$(Self::$key,)*];
        }
    };
}
strings! {
    SearchHint => ("YouTube link or search", "Ссылка YouTube или запрос"),
    Video => ("Video", "Видео"),
    Processes => ("Processes", "Процессы"),
    UnloadPlayer => ("Unload player", "Выгрузить плеер"),
    Pin => ("Always on top", "Поверх окон"),
    Watch => ("Watch for Fortnite", "Следить за Fortnite"),
    Startup => ("Start in the tray with Windows", "Запускать в трее с Windows"),
    Exit => ("Exit ForTube", "Выйти из ForTube"),
    OpenError => ("Could not open this link. Try YouTube Home.", "Не удалось открыть ссылку. Попробуй полный режим."),
    ScanError => ("Could not read the process list", "Не удалось прочитать процессы"),
    ConfirmError => ("Could not confirm the selection", "Не удалось подтвердить список"),
    Stopped => ("Processes stopped", "Завершено процессов"),
    Of => ("of", "из"),
    Cancelled => ("Cancelled or access denied. No apps were closed.", "Запрос отменён или нет прав. Ничего не закрыто."),
    StartupError => ("Could not change the startup setting.", "Не удалось изменить автозапуск."),
    InvalidSearch => ("Enter a search or a YouTube link", "Введи запрос или ссылку с YouTube"),
    WinGetMissing => ("WinGet is unavailable. Download Evergreen Runtime from Microsoft.", "WinGet недоступен. Открой сайт Microsoft и скачай Evergreen Runtime."),
    InstallHelp => ("Install Microsoft Edge WebView2 Runtime using winget install -e --id Microsoft.EdgeWebView2Runtime", "Установи Microsoft Edge WebView2 Runtime через winget install -e --id Microsoft.EdgeWebView2Runtime"),
    EpicWarning => ("Closing Epic may interrupt a download or game launch.", "Закрытие Epic может прервать загрузку или запуск игры."),
    PlayerStopped => ("The player stopped. Open the video again.", "Плеер остановился. Открой видео ещё раз."),
    Denied => ("This video requires the full YouTube site.", "Для этого видео нужен обычный YouTube."),
    NoStream => ("YouTube did not provide a compatible MP4 stream.", "YouTube не предоставил совместимый MP4-поток."),
    VideoChanged => ("The video changed. Open it again on YouTube.", "Ролик сменился. Открой его в YouTube ещё раз."),
    Consent => ("YouTube may require sign-in or consent to open this video.", "YouTube не открыл видео. Возможно, требуется вход или согласие."),
    Network => ("Could not connect to YouTube. Check your connection.", "Не удалось подключиться к YouTube. Проверь интернет."),
    ResponseLimit => ("The YouTube response was too large.", "Слишком большой ответ YouTube."),
    BadMedia => ("Could not open this stream. An H.264 MP4 stream is required.", "Не удалось открыть поток. Нужен доступный MP4 с кодеком H.264."),
    Decode => ("Could not decode the video. Check your Windows codecs.", "Не удалось декодировать видео. Проверь кодеки Windows."),
    Read => ("The stream was interrupted. Open the video again.", "Поток прервался. Открой видео ещё раз."),
    Seek => ("This stream does not support seeking.", "Этот поток не поддерживает перемотку."),
    Resolution => ("Choose a video at 1080p or below.", "Выбери видео с разрешением до 1080p."),
    Format => ("The format changed. Open the video again.", "Формат изменился. Открой видео заново."),
    Gb => ("GB", "ГБ"),
    Mb => ("MB", "МБ"),
    OpenFirst => ("Open a video on YouTube first", "Сначала открой видео на YouTube"),
    Starting => ("Starting…", "Запуск…"),
    Unloaded => ("unloaded", "выгружен"),
    Player => ("Player", "Плеер"),
    Search => ("Search", "Найти"),
    OnlyVideo => ("Video only", "Только видео"),
    Unload => ("Unload", "Выгрузить"),
    Loading => ("Opening player…", "Открываю плеер…"),
    Title => ("What’s playing?", "Что смотрим?"),
    Prompt => ("Search YouTube or paste a video link", "Вставь ссылку на видео или введи запрос для поиска"),
    Submit => ("Search  →", "Найти  →"),
    WebError => ("Could not start WebView2", "Не удалось открыть WebView2"),
    WebHelp => ("Install or repair WebView2 Runtime, then try again.", "Установи или восстанови WebView2 Runtime и повтори запуск видео."),
    Install => ("Install with WinGet", "Установить через WinGet"),
    Website => ("Microsoft website  ↗", "Сайт Microsoft  ↗"),
    Shortcuts => ("QUICK ACCESS", "БЫСТРЫЙ ДОСТУП"),
    Home => ("YouTube Home", "Главная YouTube"),
    Feed => ("Your feed and sign-in", "Лента и вход в аккаунт"),
    Subscriptions => ("Subscriptions", "Подписки"),
    NewVideos => ("New videos from your channels", "Новые видео каналов"),
    PickFirst => ("Pick a video on YouTube first", "Сначала выбери ролик на YouTube"),
    Reopen => ("Watch again", "Снова открыть"),
    Watching => ("Watching for Fortnite", "Слежу за запуском Fortnite"),
    WatchOff => ("Fortnite detection is off", "Отслеживание Fortnite выключено"),
    Review => ("Review processes  →", "Проверить процессы  →"),
    Game => ("Fortnite is running", "Fortnite запущен"),
    Background => ("Background apps", "Фоновые процессы"),
    Choose => ("Choose which apps to close before playing", "Выбери, что закрыть перед игрой"),
    Memory => ("MEMORY", "ПАМЯТЬ"),
    Available => ("Available", "Доступно"),
    Checking => ("Checking…", "Проверка…"),
    Apps => ("APPLICATIONS", "ПРИЛОЖЕНИЕ"),
    Sampling => ("Measuring usage…", "Измеряю нагрузку…"),
    Empty => ("No matching background apps", "Подходящих фоновых программ нет"),
    SortHint => ("Usage snapshot   /   Click RAM, CPU or GPU to sort", "Снимок нагрузки   /   Щёлкни по RAM, CPU или GPU для сортировки"),
    Refresh => ("Refresh    F5", "Обновить    F5"),
    Selected => ("Selected", "Выбрано"),
    Warning => ("Unsaved work may be lost", "Несохранённые данные могут пропасть"),
    Skip => ("Skip", "Пропустить"),
    Stop => ("End tasks", "Завершить"),
    Stopping => ("Closing…", "Завершаю…"),
    Replay => ("Replay", "Заново"),
    Play => ("Play", "Играть"),
    Pause => ("Pause", "Пауза"),
    Silent => ("No audio", "Без звука"),
    FullSite => ("Full YouTube", "Весь YouTube"),
    Fullscreen => ("Fullscreen", "На весь экран"),
    ModeTitle => ("ForTube     /     Video only", "ForTube     /     Только видео"),
    Closing => ("Closing WebView2…", "Закрываю WebView2…"),
    Opening => ("Opening video…", "Открываю видео…"),
    Timeout => ("WebView2 is still running. Playback did not start.", "WebView2 не завершился. Плеер не запущен."),
    NoFrames => ("No video frames are available.", "Нет кадров для воспроизведения."),
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn russian_and_fallback_ui_languages() {
        for id in [0x0419, 0x0819, 0x0019] {
            assert_eq!(Language::from_id(id).tag(), "ru-RU");
        }
        for id in [0, 0x0409, 0x0809, 0x040b, 0x0407, 0x0411, 0x0422, 0xffff] {
            assert_eq!(Language::from_id(id).tag(), "en-US");
        }
    }
    #[test]
    fn complete_english_and_russian_catalogs() {
        for &key in Text::ALL {
            let en = key.in_language(Language::English);
            let ru = key.in_language(Language::Russian);
            assert!(!en.trim().is_empty() && !ru.trim().is_empty());
            assert!(
                !en.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c)),
                "{en}"
            );
            assert_ne!(en, ru);
        }
        set_for_test(Language::Russian);
        assert_eq!(Text::OnlyVideo.get(), "Только видео");
        assert_eq!(decimal("1.2".into()), "1,2");
        set_for_test(Language::English);
        assert_eq!(Text::OnlyVideo.get(), "Video only");
        assert_eq!(decimal("1.2".into()), "1.2");
    }
}
