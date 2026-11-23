import { APP_CURRENT_VERSION } from "../updater/updaterService";
import { AboutIcon } from "./AboutIcon";

interface AboutViewProps {
  isCheckingUpdates: boolean;
  hasPendingUpdate: boolean;
  latestVersion?: string;
  onCheckUpdates: () => void;
  onOpenPendingUpdate: () => void;
}

const OFFICIAL_LINKS = {
  donations: "https://www.biglexj.com/donaciones",
  coffee: "https://buymeacoffee.com/biglexj",
  githubProfile: "https://github.com/biglexj",
  repository: "https://github.com/biglexj/Aurora-Synapse",
  issues: "https://github.com/biglexj/Aurora-Synapse/issues",
} as const;

/**
 * Vista «Acerca de» conforme a `official-support-baseline.md`:
 * protagonismo a identidad y versión, acceso cercano a actualizaciones,
 * agradecimiento al usuario y enlaces oficiales constantes del ecosistema.
 */
export function AboutView({
  isCheckingUpdates,
  hasPendingUpdate,
  latestVersion,
  onCheckUpdates,
  onOpenPendingUpdate,
}: AboutViewProps) {
  return (
    <section className="about-view" aria-label="Acerca de Synapse">
      <div className="about-hero">
        <div className="about-hero-icon">
          <img
            src="/assets/branding/icons/icon.webp"
            alt="Synapse"
            onError={(e) => {
              const target = e.currentTarget;
              if (!target.src.endsWith(".png")) {
                target.src = "/assets/branding/icons/icon.png";
              }
            }}
          />
        </div>
        <div className="about-hero-info">
          <div className="about-title-row">
            <h3>Synapse</h3>
            <span className="about-version-pill">v{APP_CURRENT_VERSION}</span>
          </div>
          <p className="about-tagline">
            Conecta tus dispositivos y dirige enlaces, texto y archivos hacia la aplicación adecuada.
          </p>
          <div className="about-meta-chips">
            <span className="about-meta-chip">Por biglexj · 2026</span>
            <span className="about-meta-chip">GNU GPL v2.0</span>
            <span className="about-meta-chip">Escritorio y Android</span>
          </div>
        </div>
      </div>

      <div className="about-update-card">
        <div className="about-update-copy">
          <span className="about-card-title">
            {hasPendingUpdate && latestVersion
              ? `Nueva versión disponible: v${latestVersion}`
              : `Versión instalada: v${APP_CURRENT_VERSION}`}
          </span>
          <span className="about-card-desc">
            Canal oficial de lanzamientos en GitHub Releases.
          </span>
        </div>
        {hasPendingUpdate ? (
          <button
            type="button"
            className="primary-action-btn"
            onClick={onOpenPendingUpdate}
          >
            Ver actualización
          </button>
        ) : (
          <button
            type="button"
            className="secondary-action-btn"
            disabled={isCheckingUpdates}
            onClick={onCheckUpdates}
          >
            {isCheckingUpdates ? "Buscando…" : "Buscar actualizaciones"}
          </button>
        )}
      </div>

      <div className="about-support-card">
        <div className="about-support-header">
          <h4>Gracias por usar Synapse</h4>
          <p>
            Synapse forma parte del ecosistema abierto de biglexj. Si te ayuda en tu flujo diario,
            puedes apoyar su desarrollo o seguir los lanzamientos desde los canales oficiales.
          </p>
        </div>

        <div className="about-links-grid">
          <a
            href={OFFICIAL_LINKS.donations}
            target="_blank"
            rel="noreferrer"
            className="about-support-link"
          >
            <span className="about-link-title"><AboutIcon name="heart" />Donaciones oficiales</span>
            <span className="about-link-sub">Yape, Plin, transferencias y web oficial</span>
          </a>
          <a
            href={OFFICIAL_LINKS.coffee}
            target="_blank"
            rel="noreferrer"
            className="about-support-link"
          >
            <span className="about-link-title"><AboutIcon name="coffee" />Buy Me a Coffee</span>
            <span className="about-link-sub">Aporte directo en línea</span>
          </a>
        </div>

        <div className="about-help-links">
          <a href="https://biglexj.com/desarrollo/aurora-synapse" target="_blank" rel="noreferrer" className="about-inline-link"><AboutIcon name="globe" />biglexj.com</a>
          <a href={OFFICIAL_LINKS.githubProfile} target="_blank" rel="noreferrer" className="about-inline-link"><AboutIcon name="github" />@biglexj</a>
          <a
            href={OFFICIAL_LINKS.repository}
            target="_blank"
            rel="noreferrer"
            className="about-inline-link"
          >
            <AboutIcon name="external" />Repositorio
          </a>
          <a
            href={OFFICIAL_LINKS.issues}
            target="_blank"
            rel="noreferrer"
            className="about-inline-link"
          >
            <AboutIcon name="bug" />Reportar un problema
          </a>
        </div>
      </div>
      <details className="about-support-card">
        <summary className="about-link-title"><AboutIcon name="shield" />Licencia e información técnica</summary>
        <p>Synapse · GNU GPL v2.0 · React, TypeScript y Rust con Tauri. Autor: biglexj.</p>
        <a className="about-inline-link" href="https://github.com/biglexj/Aurora-Synapse/blob/main/LICENSE" target="_blank" rel="noreferrer">Consultar la licencia del proyecto</a>
      </details>
    </section>
  );
}
