//! Integra el icono oficial de Windows y expone la versión de GPUI compilada.

use std::collections::HashMap;
use std::fs;

const PAQUETES: &[(&str, &str)] = &[
    ("gpui-pre", "GPUI_VERSION"),
    ("gpui-kit", "GPUI_KIT_VERSION"),
];

fn main() {
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/branding/icons/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("app.rc", embed_resource::NONE)
            .manifest_required()
            .expect("no se pudo integrar el icono oficial de Synapse");
    }

    let lock = fs::read_to_string("Cargo.lock").unwrap_or_default();
    let versiones = leer_versiones(&lock);

    for (paquete, variable) in PAQUETES {
        let version = versiones
            .get(*paquete)
            .cloned()
            .unwrap_or_else(|| "desconocida".into());
        println!("cargo:rustc-env={}={}", variable, version);
    }
}

fn leer_versiones(lock: &str) -> HashMap<String, String> {
    let mut mapa = HashMap::new();
    let mut nombre: Option<String> = None;

    for linea in lock.lines() {
        let linea = linea.trim();
        if let Some(resto) = linea.strip_prefix("name = \"") {
            nombre = resto.strip_suffix('"').map(|s| s.to_string());
        } else if let Some(resto) = linea.strip_prefix("version = \"") {
            if let (Some(n), Some(v)) = (nombre.as_ref(), resto.strip_suffix('"')) {
                mapa.insert(n.clone(), v.to_string());
            }
        }
    }

    mapa
}
