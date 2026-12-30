//! Entrada nativa de Synapse en Rust + GPUI Kit.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use synapse_lib::{
    features::{catalog, mcp, peer, screen},
    platform::{self, config},
    ui::theme,
};
use gpui_kit::{
    AppContext, AssetSource, SharedString, TitlebarOptions, WindowOptions, px, size,
};
use std::borrow::Cow;
use std::sync::Arc;
use synapse_lib::ui::app::SynapseApp;

struct SynapseAssets;

const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[
    (
        "branding/icon.webp",
        include_bytes!("../assets/branding/icons/icon.webp"),
    ),
    (
        "branding/icon.png",
        include_bytes!("../assets/branding/icons/icon.png"),
    ),
    (
        "branding/icon-transparent.png",
        include_bytes!("../assets/branding/icons/icon-transparent.png"),
    ),
    (
        "assets/icons/gallery-dl-gui/icon.webp",
        include_bytes!("../assets/icons/gallery-dl-gui/icon.webp"),
    ),
    (
        "assets/icons/luna-fetch/icon.webp",
        include_bytes!("../assets/icons/luna-fetch/icon.webp"),
    ),
    (
        "assets/icons/prisma/icon.webp",
        include_bytes!("../assets/icons/prisma/icon.webp"),
    ),
    (
        "assets/icons/prisma-upscaler/icon.webp",
        include_bytes!("../assets/icons/prisma-upscaler/icon.webp"),
    ),
    (
        "assets/icons/ely-tesia/icon.webp",
        include_bytes!("../assets/icons/ely-tesia/icon.webp"),
    ),
    (
        "assets/icons/wintts/icon.webp",
        include_bytes!("../assets/icons/wintts/icon.webp"),
    ),
    (
        "assets/icons/lyraflow/icon.webp",
        include_bytes!("../assets/icons/lyraflow/icon.webp"),
    ),
    (
        "assets/icons/davinci-flow/icon.webp",
        include_bytes!("../assets/icons/davinci-flow/icon.webp"),
    ),
    (
        "assets/icons/davinci-exportador/icon.webp",
        include_bytes!("../assets/icons/davinci-exportador/icon.webp"),
    ),
    (
        "assets/icons/mouziflow/icon.webp",
        include_bytes!("../assets/icons/mouziflow/icon.webp"),
    ),
    (
        "assets/icons/ely-intelligence/icon.webp",
        include_bytes!("../assets/icons/ely-intelligence/icon.webp"),
    ),
    (
        "assets/icons/nubix/icon.webp",
        include_bytes!("../assets/icons/nubix/icon.webp"),
    ),
    (
        "assets/icons/lienzo-gallery/icon.webp",
        include_bytes!("../assets/icons/lienzo-gallery/icon.webp"),
    ),
    (
        "assets/icons/pixi-store/icon.webp",
        include_bytes!("../assets/icons/pixi-store/icon.webp"),
    ),
    (
        "icons/biglexj-symbol.svg",
        include_bytes!("../assets/branding/icons/biglexj-symbol-white.svg"),
    ),
    (
        "icons/about-info.svg",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" fill-rule="evenodd" d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-6h2v6zm0-8h-2V7h2v2z"/></svg>"##,
    ),
    (
        "icons/about-clock.svg",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" fill-rule="evenodd" d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm3.55 13.8L11 13.07V7h1.5v5.25l3.82 2.29-.77 1.26z"/></svg>"##,
    ),
    (
        "icons/about-heart.svg",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z"/></svg>"##,
    ),
    (
        "icons/about-coffee.svg",
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="currentColor" fill-rule="evenodd" d="M18.5 3H6c-1.1 0-2 .9-2 2v5.71c0 3.83 2.95 7.18 6.78 7.29 3.96.12 7.22-3.06 7.22-7v-1h.5c1.93 0 3.5-1.57 3.5-3.5S20.43 3 18.5 3zM16 5v3H6V5h10zm2.5 3H18V5h.5c.83 0 1.5.67 1.5 1.5S19.33 8 18.5 8zM4 19h16v2H4z"/></svg>"##,
    ),
    (
        "assets/icons/aurora/icon.webp",
        include_bytes!("../assets/icons/aurora/icon.webp"),
    ),
];

impl AssetSource for SynapseAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = EMBEDDED_ASSETS.iter().find(|(name, _)| *name == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut assets = gpui_kit::assets::AllAssets.list(path)?;
        assets.extend(EMBEDDED_ASSETS.iter().filter_map(|&(name, _)| {
            name.starts_with(path).then(|| SharedString::from(name))
        }));
        Ok(assets)
    }
}

fn cli_uri_opener() -> mcp::dispatch::UriOpener {
    Arc::new(|uri: &str| platform::open_url_or_uri(uri))
}

fn start_background_services(
    runtime: &tokio::runtime::Handle,
    host_stream_opts: screen::host::HostStreamOptions,
) {
    // Servidor HTTP LAN (puerto 49295) con reintento automático si Windows aún levanta red al iniciar sesión.
    runtime.spawn(async move {
        let listener = loop {
            match tokio::net::TcpListener::bind("0.0.0.0:49295").await {
                Ok(l) => break l,
                Err(_) => tokio::time::sleep(std::time::Duration::from_secs(2)).await,
            }
        };
        peer::listening();
        let dispatch: peer::Dispatcher = Arc::new(move |app_id: &str, content: &str| {
            let app_id = app_id.to_string();
            let content = content.to_string();
            let future: peer::DispatchFuture = Box::pin(async move {
                let target = catalog::app_catalog()
                    .into_iter()
                    .find(|target| target.id == app_id)
                    .ok_or_else(|| {
                        format!("La aplicación «{app_id}» no figura en el catálogo de este equipo")
                    })?;
                if catalog::is_upcoming_status(&target.status) {
                    return Err(format!(
                        "{} todavía no está disponible en el ecosistema",
                        target.name
                    ));
                }
                catalog::dispatch_locally_desktop(&target, &content).await
            });
            future
        });
        peer::serve(listener, dispatch).await;
    });

    // Descubrimiento LAN UDP beacon (puerto 49289)
    mcp::devices::start_broadcaster();

    // Servidor de monitor PC → Teléfono en espera (puerto 49297, 0% CPU mientras no haya cliente)
    std::thread::spawn(move || {
        screen::host::start_default_on_boot(host_stream_opts);
    });

    // Puente MCP loopback (puerto 49296) con reintento breve durante arranque de Windows.
    let opener = cli_uri_opener();
    runtime.spawn(async move {
        for attempt in 0..10u8 {
            match mcp::start(opener.clone()).await {
                Ok(_) => break,
                Err(error) => {
                    if attempt == 9 {
                        eprintln!("[synapse mcp] no se pudo arrancar el puente: {error}");
                    } else {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                }
            }
        }
    });
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("no se pudo crear el runtime de Tokio");
    let handle = runtime.handle().clone();

    if let Some(position) = std::env::args().position(|arg| arg == "--gallery-pair") {
        let address = std::env::args().nth(position + 1).unwrap_or_default();
        let mut code = String::new();
        std::io::stdin().read_line(&mut code).ok();
        match handle.block_on(mcp::gallery::pair(&address, code.trim())) {
            Ok(result) => println!("{result}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }

    if std::env::args().any(|arg| arg == "--prelogin-service") {
        if let Err(error) = platform::prelogin_service::run_service_dispatcher() {
            eprintln!("synapse prelogin-service: {error}");
            std::process::exit(1);
        }
        return;
    }

    if std::env::args().any(|arg| arg == "--prelogin-host") {
        platform::prelogin_service::run_prelogin_host();
        return;
    }

    if std::env::args().any(|arg| arg == "--mcp-stdio") {
        handle.block_on(mcp::serve_stdio(cli_uri_opener()));
        return;
    }

    if std::env::args().any(|arg| arg == "--mcp-http") {
        let addr = std::env::var("SYNAPSE_MCP_ADDR")
            .or_else(|_| std::env::var("AURORA_SYNAPSE_MCP_ADDR"))
            .unwrap_or_else(|_| mcp::server::DEFAULT_BIND_ADDR.to_string());
        match handle.block_on(mcp::start_fixed(cli_uri_opener(), &addr)) {
            Ok(port) => {
                println!("synapse: puente MCP activo en http://{addr}/mcp (puerto {port})");
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
            }
            Err(error) => {
                eprintln!("synapse: no se pudo arrancar el puente MCP en {addr}: {error}");
                std::process::exit(1);
            }
        }
    }

    let is_dev = cfg!(debug_assertions)
        || std::env::args().any(|a| a == "--dev" || a == "--multi-instance" || a == "-d")
        || std::env::var("SYNAPSE_DEV").is_ok()
        || std::env::var("SYNAPSE_MULTI_INSTANCE").is_ok();
    let is_autostart = std::env::args().any(|a| a == "--autostart");
    let window_title = if is_dev { "Synapse (Dev)" } else { "Synapse" };

    #[cfg(windows)]
    let _single_instance = if !is_dev {
        match platform::acquire_single_instance(window_title) {
            Some(guard) => Some(guard),
            None => return,
        }
    } else {
        None
    };

    #[cfg(windows)]
    if !is_dev {
        platform::cleanup_legacy_autostart();
    }

    let initial_prefs = config::Preferences::load();
    screen::clipboard::set_enabled(initial_prefs.clipboard_sync);

    // Mantener el runtime Tokio vivo en segundo plano durante la vida de la app.
    std::thread::spawn(move || {
        runtime.block_on(async { std::future::pending::<()>().await });
    });
    start_background_services(&handle, initial_prefs.host_stream.clone());

    gpui_kit::application()
        .with_assets(SynapseAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply_gpui_theme(
                initial_prefs.theme_family,
                initial_prefs.theme_mode,
                gpui_kit::WindowAppearance::Dark,
                None,
                cx,
            );

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let (bounds, usar_medida_inicial) =
                platform::config::resolve_window_bounds(&initial_prefs, 480.0, 520.0, cx);
            let minimo = size(px(480.0), px(520.0));
            let window_min_size = cx
                .primary_display()
                .map_or(minimo, |monitor| minimo.min(&monitor.visible_bounds().size));
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.into()),
                    ..Default::default()
                }),
                window_bounds: Some(bounds),
                window_min_size: Some(window_min_size),
                app_id: Some("com.biglexj.synapse".into()),
                show: !is_autostart,
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, move |window, cx| {
                #[cfg(windows)]
                if usar_medida_inicial {
                    window.on_next_frame(|window, cx| {
                        platform::config::ajustar_marco_inicial(window, cx, 480.0, 520.0);
                    });
                }
                cx.new(|cx| SynapseApp::new(handle.clone(), is_dev, is_autostart, window, cx))
            })
            .expect("no se pudo abrir la ventana de Synapse");
        });

    screen::webcam::stop_active_webcam_stream();
    screen::mic::stop_active_mic_stream();
    screen::mic::restore_default_mic_if_switched();
}
