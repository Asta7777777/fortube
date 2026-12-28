//! One lazily created WebView2 controller. All COM references stay on the UI
//! apartment. Dropping the receiver also cancels a late initialization.
use crate::{engine, monitor};
use std::sync::mpsc::{self, Receiver};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::Foundation::{HWND, RECT};
use windows_core::{w, Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows_sys::Win32::Foundation::HWND as RawWindow;

// WebView2 serves this document from memory. It gives the official IFrame
// player a real embedding context. The virtual host is our manifest App ID.
// No HTTP listener, user data, script injection or files on disk.
const ORIGIN: &str = "https://io.github.asta7777777.fortube";
const EMBEDS: &str = "https://www.youtube.com/embed/";
fn frame_url(url: &str) -> String {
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
    let embed = safe.url(true).replace('&', "&amp;");
    Some(format!(
        r#"<!doctype html><html><head><meta charset="utf-8">
<meta name="referrer" content="strict-origin-when-cross-origin">
<style>html,body,iframe{{margin:0;width:100%;height:100%;border:0;display:block;background:#101014;overflow:hidden}}</style></head>
<body><iframe title="YouTube" src="{embed}&amp;origin={ORIGIN}" referrerpolicy="strict-origin-when-cross-origin"
allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share; fullscreen" allowfullscreen></iframe></body></html>"#
    ))
}
unsafe fn frame_handler(web: &ICoreWebView2, env: &ICoreWebView2Environment) -> Result<()> {
    use windows::Win32::System::Com::IStream;
    use windows_sys::Win32::UI::Shell::SHCreateMemStream;
    let context = env.clone();
    web.AddWebResourceRequestedFilter(
        &HSTRING::from(format!("{ORIGIN}/*")),
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    )?;
    let mut token = 0;
    web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move|_,args|{
        let Some(args)=args else{return Ok(())};
        let mut uri=PWSTR::null();args.Request()?.Uri(&mut uri)?;
        let url=take_pwstr(uri);
        let page=frame_page(&url).unwrap_or_default();
        let response=if page.is_empty(){
            context.CreateWebResourceResponse(None,404,w!("Not Found"),w!("Cache-Control: no-store"))?
        }else{
            let raw=SHCreateMemStream(page.as_ptr(),page.len() as u32);
            if raw.is_null(){return Err(windows_core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))}
            let data=IStream::from_raw(raw);
            context.CreateWebResourceResponse(&data,200,w!("OK"),w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nContent-Security-Policy: default-src 'none'; frame-src https://www.youtube.com; style-src 'unsafe-inline'; frame-ancestors 'none'\r\n"))?
        };
        args.SetResponse(&response)
    })),&mut token)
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
    assert!(frame_page("file:///bad").is_none());
}

pub struct Player {
    env: ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    web: ICoreWebView2,
    changes: Receiver<()>,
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
                                let p = Player::setup(context, controller)?;
                                let _ = tx.send(p);
                            }
                            Ok(())
                        },
                    ));
                    env.CreateCoreWebView2Controller(HWND(parent), &ready)?;
                }
                Ok(())
            }));
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(dir.as_os_str()),
            None,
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
        let (tx, changes) = mpsc::channel();
        web.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |_, _| {
                let _ = tx.send(());
                Ok(())
            })),
            &mut token,
        )?;
        Ok(Self {
            env,
            controller,
            web,
            changes,
        })
    }
    pub fn navigate(&self, url: &str) -> bool {
        if !engine::allowed(url) {
            return false;
        }
        unsafe { self.web.Navigate(&HSTRING::from(frame_url(url))).is_ok() }
    }
    pub fn source_change(&self) -> Option<String> {
        self.changes.try_recv().ok()?;
        while self.changes.try_recv().is_ok() {}
        let mut uri = PWSTR::null();
        unsafe { self.web.Source(&mut uri).ok()? }
        Some(canonical(&take_pwstr(uri)))
    }
    pub fn layout(&self, top: i32, w: i32, h: i32, show: bool) {
        unsafe {
            let _ = self.controller.SetBounds(RECT {
                left: 0,
                top,
                right: w,
                bottom: h.max(top + 1),
            });
            let _ = self.controller.SetIsVisible(show);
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
