//! Entrada nativa de Synapse en Rust + GPUI Kit.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use aurora_synapse_lib::{
    features::{catalog, mcp, peer},
    platform::{self, config},
    ui::theme,
};
use gpui_kit::{
    AppContext, AssetSource, Bounds, SharedString, Size, TitlebarOptions, WindowBounds,
    WindowOptions, point, px, size,
};
use std::borrow::Cow;
use std::sync::Arc;
use aurora_synapse_lib::ui::app::SynapseApp;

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

fn start_background_services(runtime: &tokio::runtime::Handle) {
    // Servidor HTTP LAN (puerto 49295)
    runtime.spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::bind("0.0.0.0:49295").await else {
            return;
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

    // Puente MCP loopback (puerto 49296)
    let opener = cli_uri_opener();
    runtime.spawn(async move {
        if let Err(error) = mcp::start(opener).await {
            eprintln!("[aurora-synapse mcp] no se pudo arrancar el puente: {error}");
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

    if std::env::args().any(|arg| arg == "--mcp-stdio") {
        handle.block_on(mcp::serve_stdio(cli_uri_opener()));
        return;
    }

    if std::env::args().any(|arg| arg == "--mcp-http") {
        let addr = std::env::var("AURORA_SYNAPSE_MCP_ADDR")
            .unwrap_or_else(|_| mcp::server::DEFAULT_BIND_ADDR.to_string());
        match handle.block_on(mcp::start_fixed(cli_uri_opener(), &addr)) {
            Ok(port) => {
                println!("aurora-synapse: puente MCP activo en http://{addr}/mcp (puerto {port})");
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
            }
            Err(error) => {
                eprintln!("aurora-synapse: no se pudo arrancar el puente MCP en {addr}: {error}");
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

    // Mantener el runtime Tokio vivo en segundo plano durante la vida de la app.
    std::thread::spawn(move || {
        runtime.block_on(async { std::future::pending::<()>().await });
    });
    start_background_services(&handle);

    let initial_prefs = config::Preferences::load();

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

            let default_size = Size {
                width: px(1080.0),
                height: px(760.0),
            };
            let bounds = if let Some(saved) = initial_prefs.window_bounds {
                Bounds {
                    origin: point(px(saved.x), px(saved.y)),
                    size: size(px(saved.width.max(460.0)), px(saved.height.max(560.0))),
                }
            } else {
                Bounds::centered(None, default_size, cx)
            };

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(460.0), px(560.0))),
                app_id: Some("com.biglexj.aurorasynapse".into()),
                show: !is_autostart,
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| SynapseApp::new(handle.clone(), is_dev, is_autostart, window, cx))
            })
            .expect("no se pudo abrir la ventana de Synapse");
        });
}
