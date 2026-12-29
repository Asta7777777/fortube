//! Window-sized layout for the original YouTube player. Only the surrounding
//! layout changes. Never replace the media node, its session or its controls.
use super::*;

const ENTER: &str = r#"(() => {
    const key = Symbol.for('fortube.window.player');
    if (window[key]) { window[key].refresh(); return; }
    const sheet = new CSSStyleSheet();
    sheet.replaceSync([
        'html[data-ft-window],html[data-ft-window] body{overflow:hidden!important;background:#000!important}',
        'html:not(:fullscreen) [data-ft-parent]{transform:none!important;contain:none!important;filter:none!important;perspective:none!important;clip-path:none!important;overflow:visible!important;will-change:auto!important;isolation:auto!important;z-index:auto!important}',
        'html:not(:fullscreen) [data-ft-player]{position:fixed!important;inset:0!important;margin:0!important;padding:0!important;width:100vw!important;height:100vh!important;max-width:none!important;max-height:none!important;transform:none!important;z-index:2147483640!important;overflow:hidden!important;border-radius:0!important;background:#000!important}',
        'html:not(:fullscreen) [data-ft-player] video.html5-main-video{width:100vw!important;height:100vh!important;top:0!important;left:0!important;object-fit:contain!important}',
        'html[data-ft-window] :is(#cinematics,#cinematics-theater-container,ytd-mini-guide-renderer):not([data-ft-parent]){display:none!important}',
        'html[data-ft-window] ytd-watch-flexy :is(#secondary,#below,#comments):not([data-ft-parent]){display:none!important}'
    ].join('\n'));
    const originals = new WeakMap();
    const hidden = 'ytd-watch-flexy :is(#secondary,#below,#comments),ytd-browse[hidden],ytd-mini-guide-renderer';
    function releaseImages() {
        for(const img of document.querySelectorAll('img[src],img[srcset]')){
            if(!img.closest(hidden) || img.closest('[data-ft-player],picture') || img.closest(hidden)?.hasAttribute('data-ft-parent')) continue;
            originals.set(img, [img.getAttribute('src'),img.getAttribute('srcset')]);
            img.removeAttribute('srcset');
            img.removeAttribute('src');
        }
    }
    function restoreImages(){
        for(const img of document.images){
            const saved=originals.get(img);
            if(!saved || img.hasAttribute('src') || img.hasAttribute('srcset')) continue;
            if(saved[1]!==null)img.setAttribute('srcset',saved[1]);
            if(saved[0]!==null)img.setAttribute('src',saved[0]);
            originals.delete(img);
        }
    }
    let timer, attempts=0, root=null, parents=[];
    function clear() {
        root?.removeAttribute('data-ft-player');
        for (const n of parents) n.removeAttribute('data-ft-parent');
        document.documentElement?.removeAttribute('data-ft-window');
        root=null; parents=[];
    }
    function apply() {
        clearTimeout(timer);
        const shorts = location.pathname.startsWith('/shorts/');
        const active = document.querySelector('ytd-reel-video-renderer[is-active]');
        const p = (shorts && active?.querySelector('#shorts-player,.html5-video-player')) ||
            (shorts && document.querySelector('#shorts-player')) ||
            document.querySelector('ytd-watch-flexy:not([hidden]) #movie_player') ||
            document.getElementById('movie_player') ||
            document.querySelector('ytm-player .html5-video-player, .html5-video-player');
        if (!p || !document.body || p.closest('[hidden]')) {
            if (root && !root.isConnected) clear();
            if (++attempts < 40) timer=setTimeout(apply,250);
            return;
        }
        if (p===root && parents[0]===p.parentElement && p.hasAttribute('data-ft-player')) return;
        clear();
        root=p;
        for(let n=p.parentElement;n && n!==document.documentElement;n=n.parentElement) {
            parents.push(n);
            n.setAttribute('data-ft-parent','');
        }
        document.documentElement.setAttribute('data-ft-window','');
        p.setAttribute('data-ft-player','');
        releaseImages();
        window.dispatchEvent(new Event('resize'));
    }
    function refresh() { attempts=0; apply(); }
    const events=['yt-navigate-finish','yt-page-data-updated','yt-player-updated','yt-reel-active-index-change'];
    document.adoptedStyleSheets=[...document.adoptedStyleSheets,sheet];
    for(const name of events) document.addEventListener(name,refresh);
    window[key]={refresh,exit(){
        clearTimeout(timer);
        for(const name of events) document.removeEventListener(name,refresh);
        clear();
        restoreImages();
        document.adoptedStyleSheets=document.adoptedStyleSheets.filter(s=>s!==sheet);
        delete window[key];
        window.dispatchEvent(new Event('resize'));
    }};
    refresh();
})()"#;

impl Player {
    pub fn release_cache(&self) {
        unsafe {
            // Reclaim disposable browser caches and unreachable JS objects once.
            // Never trim working sets, suspend the tab or clear site data.
            for (method, params) in [
                (
                    w!("Memory.simulatePressureNotification"),
                    w!("{\"level\":\"critical\"}"),
                ),
                (w!("HeapProfiler.collectGarbage"), w!("{}")),
            ] {
                let _ = self.web.CallDevToolsProtocolMethod(
                    method,
                    params,
                    &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, _| {
                        #[cfg(test)]
                        println!("CACHE {result:?}");
                        result
                    })),
                );
            }
        }
    }
    pub fn compact(&self, enable: bool) {
        if enable && self.source().as_deref().and_then(engine::clip).is_none() {
            return;
        }
        let script = if enable {
            ENTER
        } else {
            "window[Symbol.for('fortube.window.player')]?.exit()"
        };
        unsafe {
            let _ = self.web.ExecuteScript(&HSTRING::from(script), None);
        }
    }
}
