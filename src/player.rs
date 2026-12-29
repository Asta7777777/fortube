//! One lazily created WebView2 controller. All COM references stay on the UI
//! apartment. Dropping the receiver also cancels a late initialization.
mod compact;
mod handoff;
use crate::{engine, monitor};
pub use handoff::{Capture, Closing};
use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::Foundation::{HWND, RECT};
use windows_core::{w, Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows_sys::Win32::{
    Foundation::HWND as RawWindow,
    UI::{
        Input::KeyboardAndMouse::{VK_ESCAPE, VK_F11},
        WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};

// Only wake the UI thread. WebView2 can block its own calls inside an
// accelerator callback. Never resize the window or query COM from there.
pub const SOURCE: u32 = WM_APP + 20;
pub const TITLE: u32 = WM_APP + 21;
pub const SCREEN: u32 = WM_APP + 22;
pub const KEY: u32 = WM_APP + 23;
pub const NAVIGATED: u32 = WM_APP + 25;
pub const FAILED: u32 = WM_APP + 24;

// WebView2 serves this document from memory. It gives the official IFrame
// player a real embedding context. The virtual host is our manifest App ID.
// No HTTP listener, user data or files on disk.
const ORIGIN: &str = "https://io.github.asta7777777.fortube";
const EMBEDS: &str = "https://www.youtube.com/embed/";
fn frame_url(url: &str) -> String {
    #[cfg(test)]
    if url.starts_with("https://www.youtube.com/watch?v=ForTube_000&") {
        return TEST_URL.to_owned();
    }
    match url.strip_prefix(EMBEDS) {
        Some(rest) => format!("{ORIGIN}/embed/{rest}"),
        None => url.to_owned(),
    }
}
fn canonical(url: &str) -> String {
    match url
        .strip_prefix(ORIGIN)
        .and_then(|s| s.strip_prefix("/embed/"))
    {
        Some(rest) => format!("{EMBEDS}{rest}"),
        None => url.to_owned(),
    }
}
fn frame_page(url: &str) -> Option<String> {
    // Build the markup exclusively from a validated ID and bounded integer.
    let safe = engine::clip(&canonical(url))?;
    let mut embed = safe.url(true).replace('&', "&amp;");
    if url.contains("autoplay=0") {
        embed = embed.replace("autoplay=1", "autoplay=0");
    }
    let volume = url
        .split('&')
        .find_map(|s| s.strip_prefix("volume="))
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|v| *v <= 100)
        .unwrap_or(80);
    Some(format!(
        r#"<!doctype html><html><head><meta charset="utf-8">
<meta name="referrer" content="strict-origin-when-cross-origin">
<style>html,body,iframe{{margin:0;width:100%;height:100%;border:0;display:block;background:#101014;overflow:hidden}}</style></head>
<body><iframe id="clip" title="YouTube" src="{embed}&amp;origin={ORIGIN}&amp;enablejsapi=1" referrerpolicy="strict-origin-when-cross-origin"
allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share; fullscreen" allowfullscreen></iframe>
<script>
function onYouTubeIframeAPIReady(){{
    new YT.Player('clip',{{events:{{onReady:function(e){{
        const p=e.target;
        p.setVolume({volume});
        if({volume}===0)p.mute();
        let last=-1;
        setInterval(()=>{{
            const sec=Math.floor(p.getCurrentTime());
            if(sec!==last&&sec>=0&&sec<86400){{last=sec;document.title='ForTubePosition='+sec;}}
        }},1000);
    }}}}}});
}}
</script><script src="https://www.youtube.com/iframe_api"></script></body></html>"#
    ))
}
#[cfg(test)]
const TEST_URL: &str = "https://io.github.asta7777777.fortube/embed/ForTube_000";
#[cfg(test)]
const TEST_DOCUMENT: &str = r#"<!doctype html>
<title>ForTube loading</title>
<script>
function ready(frame) {
    const inner = frame.contentDocument;
    function settled() {
        if (document.fullscreenElement === frame && inner.fullscreenElement) {
            document.title = 'ForTube fullscreen';
        } else if (!document.fullscreenElement && !inner.fullscreenElement) {
            document.title = 'ForTube fixture';
        }
    }
    inner.addEventListener('fullscreenchange', settled);
    document.addEventListener('fullscreenchange', settled);
    settled();
}
</script>
<body style="margin:0">
<div id="movie_player"></div>
<script>
const fixture = document.getElementById("movie_player");
fixture.getVideoData = () => ({video_id: 'ForTube_000'});
fixture.getCurrentTime = () => 2.3;
const visits=Number(localStorage.getItem('testVisits') || 0) + 1;
localStorage.setItem('testVisits',visits);
const track = name => ({url:'https://fixture.googlevideo.com/videoplayback?fixture='+name,height:720,
    mimeType:'video/mp4; codecs="avc1, mp4a"'});
window.variant = visits===1?'retry':'restricted';
fixture.getPlayerResponse = () => ({
    videoDetails:{videoId:'ForTube_000',title:'ForTube   /   720p'},
    playabilityStatus:{status:window.variant==='restricted'?'LOGIN_REQUIRED':'OK'},
    streamingData:{formats:window.variant==='retry'?[track('missing'),track('clock')]:
        window.variant==='missing'?[track('missing')]:[]}
});
if(visits>1){
    const src=document.createElement('canvas'), ctx=src.getContext('2d');
    const video=document.createElement('video');
    video.className='html5-main-video';video.autoplay=true;video.muted=true;
    fixture.append(video);window.originalVideo=video;
    setInterval(()=>{ctx.fillStyle='hsl('+(Date.now()/20%360)+' 80% 60%)';ctx.fillRect(0,0,300,150);},50);
    video.srcObject=src.captureStream(20);video.play();
}
</script>
<iframe style="width:100vw;height:100vh;border:0" allow="fullscreen" allowfullscreen
 onload="ready(this)"
 srcdoc="<body style='margin:0'><video muted style='width:100vw;height:100vh'></video></body>"></iframe>"#;

unsafe fn frame_handler(web: &ICoreWebView2, env: &ICoreWebView2Environment) -> Result<()> {
    use windows::Win32::System::Com::IStream;
    use windows_sys::Win32::UI::Shell::SHCreateMemStream;
    let context = env.clone();
    web.AddWebResourceRequestedFilter(
        &HSTRING::from(format!("{ORIGIN}/*")),
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    )?;
    let mut token = 0;
    web.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            args.Request()?.Uri(&mut uri)?;
            let url = take_pwstr(uri);
            let page = frame_page(&url).unwrap_or_default();
            let headers = w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nContent-Security-Policy: default-src 'none'; frame-src https://www.youtube.com; style-src 'unsafe-inline'; script-src 'unsafe-inline' https://www.youtube.com https://s.ytimg.com; frame-ancestors 'none'\r\n");
            #[cfg(test)]
            let (page, headers) = if url == TEST_URL {
                println!("FULLSCREEN serving local iframe");
                (TEST_DOCUMENT.to_owned(), w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n"))
            } else if url.starts_with(&format!("{TEST_URL}?")) {
                let body=r#"<!DOCTYPE html><body style="margin:0"><iframe allowfullscreen style="border:0;width:100vw;height:100vh" srcdoc="&lt;video muted&gt;&lt;/video&gt;"></iframe><script>document.title='ForTube light fixture'</script>"#;
                (body.into(),w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n"))
            } else {
                (page, headers)
            };
            let response = if page.is_empty() {
                context.CreateWebResourceResponse(None,404,w!("Not Found"),w!("Cache-Control: no-store"))?
            } else {
                let raw = SHCreateMemStream(page.as_ptr(),page.len() as u32);
                if raw.is_null() {
                    return Err(windows_core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))
                }
                let data=IStream::from_raw(raw);
                context.CreateWebResourceResponse(&data,200,w!("OK"),headers)?
            };
            args.SetResponse(&response)
        })), &mut token
    )
}
#[cfg(test)]
#[test]
fn local_frame_only_emits_a_validated_link() {
    let url = "https://www.youtube.com/embed/01a_bcDdE-2?start=54&autoplay=1";
    assert_eq!(canonical(&frame_url(url)), url);
    assert_eq!(
        canonical("https://io.github.asta7777777.fortube.invalid/embed/01a_bcDdE-2"),
        "https://io.github.asta7777777.fortube.invalid/embed/01a_bcDdE-2"
    );
    let page = frame_page(&frame_url(&format!("{url}&evil=<injected>"))).unwrap();
    assert!(page.contains("start=54") && !page.contains("injected"));
    assert!(page.contains("fullscreen\" allowfullscreen"));
    assert!(frame_page("file:///bad").is_none());
}

pub struct Player {
    env: ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    web: ICoreWebView2,
    bounds: Cell<Option<(i32, i32, i32)>>,
    visible: Cell<bool>,
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
pub fn start(parent: RawWindow) -> Option<Receiver<Player>> {
    #[cfg(test)]
    let dir = std::env::temp_dir().join(format!("ForTube-player-test-{}", std::process::id()));
    #[cfg(not(test))]
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("ForTube")
        .join("WebProfile");
    std::fs::create_dir_all(&dir).ok()?;
    let (tx, rx) = mpsc::channel();
    unsafe {
        let complete =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
                result?;
                if let Some(env) = env {
                    let context = env.clone();
                    let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |result, controller| {
                            result?;
                            if let Some(controller) = controller {
                                controller.SetIsVisible(false)?;
                                let p = Player::setup(context, controller, parent)?;
                                let _ = tx.send(p);
                            }
                            Ok(())
                        },
                    ));
                    env.CreateCoreWebView2Controller(HWND(parent), &ready)?;
                }
                Ok(())
            }));
        let options = CoreWebView2EnvironmentOptions::default();
        options.set_language(crate::lang::current().tag().into());
        let options: ICoreWebView2EnvironmentOptions = options.into();
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(dir.as_os_str()),
            &options,
            &complete,
        )
        .ok()?;
    }
    Some(rx)
}
impl Player {
    unsafe fn setup(
        env: ICoreWebView2Environment,
        controller: ICoreWebView2Controller,
        parent: RawWindow,
    ) -> Result<Self> {
        let web = controller.CoreWebView2()?;
        frame_handler(&web, &env)?;
        let settings = web.Settings()?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        if let Ok(s) = settings.cast::<ICoreWebView2Settings4>() {
            let _ = s.SetIsPasswordAutosaveEnabled(false);
            let _ = s.SetIsGeneralAutofillEnabled(false);
        }
        if let Ok(v) = web.cast::<ICoreWebView2_19>() {
            let _ = v.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        }
        let mut token = 0;
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let target = take_pwstr(uri);
                    if target != "about:blank" && !engine::allowed(&canonical(&target)) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|web, args| {
                if let (Some(web), Some(args)) = (web, args) {
                    args.SetHandled(true)?;
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let target = take_pwstr(uri);
                    if engine::allowed(&target) {
                        web.Navigate(&HSTRING::from(target))?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |_, _| {
                PostMessageW(parent, SOURCE, 0, 0);
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                PostMessageW(parent, NAVIGATED, 0, 0);
                Ok(())
            })),
            &mut token,
        )?;
        web.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |_, _| {
                PostMessageW(parent, TITLE, 0, 0);
                Ok(())
            })),
            &mut token,
        )?;
        web.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| {
                #[cfg(test)]
                println!("FULLSCREEN element changed");
                PostMessageW(parent, SCREEN, 0, 0);
                Ok(())
            })),
            &mut token,
        )?;
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if matches!(
                        kind,
                        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    ) {
                        PostMessageW(parent, FAILED, 0, 0);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut key = 0;
                args.VirtualKey(&mut key)?;
                let key = key as u16;
                if !matches!(key, VK_ESCAPE | VK_F11) {
                    return Ok(());
                }
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                // Let Escape reach YouTube's own controls and fullscreen API.
                if key == VK_F11 {
                    args.SetHandled(true)?;
                }
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    args.PhysicalKeyStatus(&mut status)?;
                    if !status.WasKeyDown.as_bool() {
                        PostMessageW(parent, KEY, key as usize, 0);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(Self {
            env,
            controller,
            web,
            bounds: Cell::new(None),
            visible: Cell::new(false),
        })
    }
    pub fn fullscreen(&self) -> bool {
        let mut active = windows_core::BOOL::default();
        unsafe { self.web.ContainsFullScreenElement(&mut active).is_ok() && active.as_bool() }
    }
    pub fn exit_fullscreen(&self) {
        // F11 or a Fortnite review may end fullscreen before the web player
        // does. Leave the top document's fullscreen state without a reload.
        if self.fullscreen() {
            unsafe {
                let _ = self.web.ExecuteScript(
                    w!("if(document.fullscreenElement){document.exitFullscreen().catch(()=>{})}"),
                    None,
                );
            }
        }
    }
    pub fn focus(&self) {
        unsafe {
            let _ = self
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
    pub fn navigate(&self, url: &str) -> bool {
        if !engine::allowed(url) {
            return false;
        }
        unsafe { self.web.Navigate(&HSTRING::from(frame_url(url))).is_ok() }
    }
    pub fn source(&self) -> Option<String> {
        let mut uri = PWSTR::null();
        unsafe { self.web.Source(&mut uri).ok()? }
        Some(canonical(&take_pwstr(uri)))
    }
    pub fn layout(&self, top: i32, w: i32, h: i32, show: bool) {
        unsafe {
            let size = (top, w, h);
            if show && self.bounds.get() != Some(size) {
                let rect = RECT {
                    left: 0,
                    top,
                    right: w,
                    bottom: h.max(top + 1),
                };
                if self.controller.SetBounds(rect).is_ok() {
                    self.bounds.set(Some(size));
                }
            }
            if self.visible.get() != show && self.controller.SetIsVisible(show).is_ok() {
                self.visible.set(show);
            }
        }
    }
    pub fn title(&self) -> Option<String> {
        let mut ptr = PWSTR::null();
        unsafe { self.web.DocumentTitle(&mut ptr).ok()? }
        let title = take_pwstr(ptr);
        let clean = title.trim().trim_end_matches(" - YouTube");
        (!clean.is_empty()
            && clean != "YouTube"
            && !clean.contains("://")
            && !clean.contains("io.github.asta7777777.fortube"))
        .then(|| clean.chars().take(100).collect())
    }
    #[cfg(test)]
    pub fn audio(&self) -> bool {
        let mut playing = windows_core::BOOL::default();
        unsafe {
            self.web
                .cast::<ICoreWebView2_8>()
                .is_ok_and(|v| v.IsDocumentPlayingAudio(&mut playing).is_ok())
                && playing.as_bool()
        }
    }
    pub fn ram(&self) -> Option<u64> {
        unsafe {
            let items = self
                .env
                .cast::<ICoreWebView2Environment8>()
                .ok()?
                .GetProcessInfos()
                .ok()?;
            let mut n = 0;
            items.Count(&mut n).ok()?;
            let mut total = 0;
            for i in 0..n {
                let mut pid = 0;
                items.GetValueAtIndex(i).ok()?.ProcessId(&mut pid).ok()?;
                if pid > 0 {
                    total += monitor::process_ram(pid as u32);
                }
            }
            (total > 0).then_some(total)
        }
    }
}

// Capture one public test clip on the disposable Windows runner. The shipping
// binary has no capture path. The test never opens a personal video profile.
#[cfg(test)]
impl Player {
    pub fn test_bounds(&self) -> [i32; 4] {
        let mut r = RECT::default();
        unsafe {
            self.controller.Bounds(&mut r).unwrap();
        }
        [r.left, r.top, r.right, r.bottom]
    }

    // A real HTML fullscreen request inside an iframe, with no external
    // service, login, codec or media download required for this regression.
    pub fn test_document(&self) {
        unsafe {
            self.web.Navigate(&HSTRING::from(TEST_URL)).unwrap();
        }
    }

    pub fn test_request(&self) {
        assert_eq!(self.title().as_deref(), Some("ForTube fixture"));
        assert_eq!(
            self.source().as_deref(),
            Some("https://www.youtube.com/embed/ForTube_000")
        );
        let args = r#"{"expression":"document.querySelector('iframe').contentDocument.querySelector('video').requestFullscreen().then(()=>true).catch(e=>e.message)","userGesture":true,"awaitPromise":true,"returnByValue":true}"#;
        unsafe {
            self.web
                .CallDevToolsProtocolMethod(
                    w!("Runtime.evaluate"),
                    &HSTRING::from(args),
                    &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                        |result, response| {
                            println!("FULLSCREEN request {result:?} {response}");
                            Ok(())
                        },
                    )),
                )
                .unwrap();
        }
    }

    pub fn test_visits(&self) -> Receiver<String> {
        self.test_query("Number(localStorage.getItem('testVisits'))")
    }
    pub fn test_query(&self, script: &str) -> Receiver<String> {
        let (tx, rx) = mpsc::channel();
        unsafe {
            self.web
                .ExecuteScript(
                    &HSTRING::from(script),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |result, text| {
                        let _ = tx.send(text);
                        result
                    })),
                )
                .unwrap();
        }
        rx
    }
    pub fn test_leave(&self) {
        unsafe {
            self.web
                .ExecuteScript(
                    w!("document.querySelector('iframe').contentDocument.exitFullscreen()"),
                    None,
                )
                .unwrap();
        }
    }
    pub fn test_frame(&self) -> Receiver<bool> {
        use std::ptr::null_mut;
        use windows::Win32::System::Com::IStream;
        use windows_sys::Win32::{System::Com::*, UI::Shell::SHCreateStreamOnFileEx};
        let (tx, rx) = mpsc::channel();
        unsafe {
            let mut raw = null_mut();
            std::fs::create_dir_all("out").unwrap();
            let dest = std::env::current_dir()
                .unwrap()
                .join("out")
                .join("embed-test.png");
            assert!(
                SHCreateStreamOnFileEx(
                    monitor::wide(dest.to_str().unwrap()).as_ptr(),
                    STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE,
                    0,
                    1,
                    null_mut(),
                    &mut raw
                ) >= 0
            );
            let stream = IStream::from_raw(raw);
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let _ = tx.send(result.is_ok());
                Ok(())
            }));
            self.web
                .CapturePreview(
                    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                    &stream,
                    &handler,
                )
                .unwrap();
        }
        rx
    }
}
