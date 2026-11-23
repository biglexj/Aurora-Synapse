import { useState, useEffect, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";
import { GalleryConnectionSettings } from "./features/gallery/GalleryConnectionSettings";
import { PcQrConnection } from "./features/gallery/PcQrConnection";
import { McpStatusPanel } from "./features/mcp/McpStatusPanel";
import {
  AppConnection,
  describeConnection,
  fetchAppConnections,
} from "./features/mcp/appConnections";
import { UpdateModalDialog } from "./features/updater/UpdateModalDialog";
import { Toast } from "./features/updater/Toast";
import { checkAppUpdates } from "./features/updater/updaterService";
import { UpdateCheckResult } from "./features/updater/types";
import { AboutView } from "./features/about/AboutView";
import { ModalDialog } from "./shared/ModalDialog";
import {
  THEME_FAMILIES,
  ThemeFamily,
  ThemeMode,
  EffectiveMode,
  applyThemeToDocument,
  getSystemMode,
  loadThemeFamily,
  loadThemeMode,
  parseThemeFamily,
  parseThemeMode,
  saveThemeFamily,
  saveThemeMode,
} from "./shared/theme";

interface AppTarget {
  id: string;
  name: string;
  category: string;
  description: string;
  icon_path: string;
  icon_emoji?: string;
  accent_color: string;
  uri_scheme: string;
  web_url?: string;
  port: number;
  supported_domains: string[];
  is_web_app: boolean;
  status: "BETA" | "EXPERIMENTAL" | "PROXIMAMENTE" | "INTERNO" | "DISPONIBLE" | string;
  platforms: string[];
}

interface DeviceNode {
  id: string;
  name: string;
  device_type: string;
  ip: string;
  is_local: boolean;
  os: string;
}

interface ClassificationResult {
  recommended_app_id: string;
  reason: string;
  detected_type: string;
}

interface SynapseSettings {
  autostart: boolean;
  minimize_to_tray: boolean;
  lan_discovery: boolean;
}

export default function App() {
  const [apps, setApps] = useState<AppTarget[]>([]);
  const [devices, setDevices] = useState<DeviceNode[]>([]);
  const [selectedDevice, setSelectedDevice] = useState<string>("local_pc");
  const [selectedPlatform, setSelectedPlatform] = useState<string>("windows");
  const [inputText, setInputText] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [selectedCategory, setSelectedCategory] = useState<string>("Aplicaciones");
  const [classification, setClassification] = useState<ClassificationResult | null>(null);
  const [statusMessage, setStatusMessage] = useState<{ text: string; type: "success" | "error" | "info" } | null>(null);
  const [isDispatching, setIsDispatching] = useState<boolean>(false);
  const [failedIcons, setFailedIcons] = useState<Record<string, boolean>>({});

  // Mobile & Theme State
  const [isMobile, setIsMobile] = useState<boolean>(false);
  const [themeFamily, setThemeFamily] = useState<ThemeFamily>(() => loadThemeFamily());
  const [theme, setTheme] = useState<ThemeMode>(() => loadThemeMode());
  const [systemMode, setSystemMode] = useState<EffectiveMode>(() => getSystemMode());
  const [androidBgResident, setAndroidBgResident] = useState<boolean>(true);
  const [androidAutoBoot, setAndroidAutoBoot] = useState<boolean>(false);

  // Settings Modal
  const [isSettingsOpen, setIsSettingsOpen] = useState<boolean>(false);
  const [settings, setSettings] = useState<SynapseSettings>({
    autostart: false,
    minimize_to_tray: true,
    lan_discovery: true,
  });

  // Panel de estado del puente MCP
  const [isMcpOpen, setIsMcpOpen] = useState<boolean>(false);
  const [settingsTab, setSettingsTab] = useState<"connections" | "appearance" | "general" | "about">("connections");

  const openSettingsAt = (tab: "connections" | "appearance" | "general" | "about") => {
    setSettingsTab(tab);
    setIsSettingsOpen(true);
  };

  // Conexión en vivo de las apps del catálogo con el puente MCP
  const [appConnections, setAppConnections] = useState<Record<string, AppConnection>>({});

  // LAN PC IP State (Configuración de destino para móvil -> PC)
  const [pcIp, setPcIp] = useState<string>(() => {
    return localStorage.getItem("synapse_pc_ip") || "192.168.1.121";
  });
  const [pingStatus, setPingStatus] = useState<"idle" | "testing" | "ok" | "fail">("idle");

  const handlePcIpChange = (ip: string) => {
    setPcIp(ip);
    localStorage.setItem("synapse_pc_ip", ip);
  };

  const testPcConnection = async () => {
    setPingStatus("testing");
    try {
      const controller = new AbortController();
      const timeoutId = setTimeout(() => controller.abort(), 3000);
      const res = await fetch(`http://${pcIp}:49295/status`, {
        signal: controller.signal,
        headers: { Accept: "application/json" },
      });
      clearTimeout(timeoutId);
      if (res.ok) {
        setPingStatus("ok");
        setToastMessage(`✅ PC Synapse Online en http://${pcIp}:49295`);
        setToastType("success");
      } else {
        setPingStatus("fail");
        setToastMessage(`⚠️ Respuesta anormal (${res.status}) desde ${pcIp}:49295`);
        setToastType("warning");
      }
    } catch {
      setPingStatus("fail");
      setToastMessage(`❌ Sin conexión con ${pcIp}:49295. Verifica Wi-Fi y firewall.`);
      setToastType("warning");
    }
  };

  // Auto-updater State (Core-Docs Standard)
  const [pendingUpdate, setPendingUpdate] = useState<UpdateCheckResult | null>(null);
  const [showUpdateModal, setShowUpdateModal] = useState<boolean>(false);
  const [isCheckingUpdates, setIsCheckingUpdates] = useState<boolean>(false);
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const [toastType, setToastType] = useState<"success" | "warning" | "info">("success");

  // Silent update check on mount (Core-Docs Req #1)
  useEffect(() => {
    checkAppUpdates()
      .then((res) => {
        if (res.available) {
          setPendingUpdate(res);
        }
      })
      .catch(() => {
        // Silencioso al inicio en caso de fallas de red
      });
  }, []);

  const handleManualUpdateCheck = async () => {
    setIsCheckingUpdates(true);
    try {
      const res = await checkAppUpdates();
      if (res.available) {
        setIsSettingsOpen(false); // Cierre síncrono del modal secundario (Core-Docs Req #3)
        setPendingUpdate(res);
        setShowUpdateModal(true);
      } else {
        setToastMessage("¡Estás en la última versión de Synapse!");
        setToastType("success");
      }
    } catch {
      setToastMessage("No se pudo comprobar la actualización. Revisa tu conexión a internet.");
      setToastType("warning");
    } finally {
      setIsCheckingUpdates(false);
    }
  };

  useEffect(() => {
    applyThemeToDocument(themeFamily, theme);
    saveThemeFamily(themeFamily);
    saveThemeMode(theme);

    const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    const handleMediaChange = () => {
      setSystemMode(getSystemMode());
      applyThemeToDocument(themeFamily, theme);
    };
    const handleStorageChange = (event: StorageEvent) => {
      if (event.key === "synapse_theme_family") {
        setThemeFamily(parseThemeFamily(event.newValue));
      } else if (event.key === "synapse_theme") {
        setTheme(parseThemeMode(event.newValue));
      }
    };

    mediaQuery.addEventListener("change", handleMediaChange);
    window.addEventListener("storage", handleStorageChange);
    return () => {
      mediaQuery.removeEventListener("change", handleMediaChange);
      window.removeEventListener("storage", handleStorageChange);
    };
  }, [themeFamily, theme]);

  useEffect(() => {
    loadInitialData();

    // Listen for tray settings event
    const unlisten = listen("synapse://open-settings", () => {
      setIsSettingsOpen(true);
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Conexión en vivo de las aplicaciones con el puente MCP.
  //
  // Solo tiene sentido en escritorio: el puente arranca en la PC y las apps
  // conectadas (Gallery-DL, Luna Fetch, Prisma, ...) viven en ella. En movil el
  // comando responde "sin puente" y no hay nada que pintar.
  useEffect(() => {
    if (isMobile) return;

    let active = true;
    const refresh = async () => {
      try {
        const connections = await fetchAppConnections();
        if (active) setAppConnections(connections);
      } catch (error) {
        console.error("Error consultando la conexión de las aplicaciones:", error);
      }
    };

    void refresh();
    const timer = window.setInterval(() => { void refresh(); }, 20000);
    return () => { active = false; window.clearInterval(timer); };
  }, [isMobile]);

  const loadInitialData = async () => {
    try {
      const mobileCheck = await invoke<boolean>("is_mobile_platform").catch(() => /Android|iPhone|iPad/i.test(navigator.userAgent));
      const isMob = Boolean(mobileCheck) || /Android|iPhone|iPad/i.test(navigator.userAgent);
      const registeredApps = await invoke<AppTarget[]>("get_registered_apps");
      const pairedDevices = await invoke<DeviceNode[]>("get_paired_devices", { isMobile: isMob });
      const currentSettings = await invoke<SynapseSettings>("get_synapse_settings");
      
      setApps(registeredApps);
      setDevices(pairedDevices);
      setSettings(currentSettings);
      setIsMobile(isMob);

      // Default platform selection based on active OS
      if (isMob) {
        setSelectedPlatform("android");
        setSelectedDevice("android_phone");
      } else {
        setSelectedPlatform("all");
        setSelectedDevice("local_pc");
      }
    } catch (err) {
      console.error("Error al cargar datos iniciales:", err);
    }
  };

  useEffect(() => {
    if (!inputText.trim()) {
      setClassification(null);
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const result = await invoke<ClassificationResult>("classify_intent", { input: inputText });
        setClassification(result);
      } catch (err) {
        console.error("Error clasificando intención:", err);
      }
    }, 150);

    return () => clearTimeout(timer);
  }, [inputText]);

  const handleDeviceChange = (devId: string) => {
    setSelectedDevice(devId);
    const dev = devices.find((d) => d.id === devId);
    if (dev?.os) {
      setSelectedPlatform(dev.os);
    }
  };

  useEffect(() => {
    let active = true;
    const refresh = async () => {
      try {
        const found = await invoke<DeviceNode[]>("get_paired_devices", { isMobile });
        if (active) {
          setDevices(found);
          setSelectedDevice((current) => {
            if (found.some((d) => d.id === current)) return current;
            return isMobile ? "android_phone" : "local_pc";
          });
        }
      } catch { /* conservar el último inventario observado */ }
    };
    const timer = window.setInterval(() => { void refresh(); }, 5000);
    return () => { active = false; window.clearInterval(timer); };
  }, [isMobile]);

  const handleDispatch = async (targetAppId?: string, overrideDeviceId?: string) => {
    const appId = targetAppId || classification?.recommended_app_id;
    if (!appId) return;

    const targetApp = apps.find((a) => a.id === appId);
    if (targetApp && isUpcomingStatus(targetApp.status)) {
      setStatusMessage({
        text:
          targetApp.status === "INTERNO"
            ? `${targetApp.name} está en desarrollo interno y todavía no es pública.`
            : `${targetApp.name} estará disponible próximamente en el ecosistema.`,
        type: "info",
      });
      return;
    }

    // Si es móvil y la app es exclusiva de PC (no soporta Android ni es web), enrutar a la PC central
    let devId = overrideDeviceId || selectedDevice;
    if (isMobile && targetApp && !targetApp.platforms.includes("android") && !targetApp.is_web_app) {
      devId = "local_pc";
    }

    setIsDispatching(true);
    setStatusMessage({
      text: devId === "local_pc" && isMobile
        ? `Enviando a ${targetApp?.name} en la PC (${pcIp})...`
        : `Despachando con Synapse...`,
      type: "info",
    });

    try {
      const res = await invoke<string>("dispatch_content", {
        appId,
        content: inputText,
        targetDeviceId: devId,
        pcIp: pcIp,
      });
      setStatusMessage({ text: res, type: "success" });
      setInputText("");
    } catch (err) {
      setStatusMessage({ text: String(err), type: "error" });
    } finally {
      setIsDispatching(false);
      setTimeout(() => setStatusMessage(null), 5000);
    }
  };

  const handleToggleAutostart = async () => {
    try {
      const nextState = !settings.autostart;
      await invoke("set_autostart_setting", { enable: nextState });
      setSettings((prev) => ({ ...prev, autostart: nextState }));
    } catch (err) {
      console.error("Error al cambiar autostart:", err);
    }
  };

  const handleToggleMinimizeToTray = async () => {
    try {
      const nextState = !settings.minimize_to_tray;
      await invoke("set_minimize_to_tray_setting", { enable: nextState });
      setSettings((prev) => ({ ...prev, minimize_to_tray: nextState }));
    } catch (err) {
      console.error("Error al cambiar minimizar a bandeja:", err);
    }
  };

  const categories = useMemo(() => {
    return ["Aplicaciones", "Web", "Multimedia", "IA", "Desarrollo", "Utilidades", "Experimentos"];
  }, []);

  const platformsList = useMemo(() => {
    return [
      { id: "all", label: "Todos los S.O.", icon: "🌌" },
      { id: "android", label: "Android (Móvil)", icon: "📱" },
      { id: "windows", label: "Windows (PC)", icon: "🖥️" },
      { id: "web", label: "Web Apps", icon: "🌐" },
      { id: "linux", label: "Linux", icon: "🐧" },
    ];
  }, []);

  const filteredApps = useMemo(() => {
    return apps.filter((app) => {
      const matchesSearch =
        app.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
        app.description.toLowerCase().includes(searchQuery.toLowerCase()) ||
        app.category.toLowerCase().includes(searchQuery.toLowerCase());

      let matchesCat = false;
      if (selectedCategory === "Aplicaciones") {
        matchesCat = !app.is_web_app;
      } else if (selectedCategory === "Web") {
        matchesCat = app.is_web_app;
      } else if (selectedCategory === "Experimentos") {
        // Ninguna app declara la categoria "Experimentos": la pestaña agrupa
        // por estado EXPERIMENTAL. Sin esto la pestana salia siempre vacia.
        matchesCat = app.status === "EXPERIMENTAL";
      } else {
        matchesCat = app.category === selectedCategory;
      }

      let matchesPlatform = true;
      if (selectedPlatform === "all") {
        matchesPlatform = true;
      } else if (selectedPlatform === "web") {
        matchesPlatform = app.is_web_app || (app.platforms && app.platforms.includes("web"));
      } else if (selectedPlatform === "android") {
        matchesPlatform = app.platforms && app.platforms.includes("android");
      } else if (selectedPlatform === "windows") {
        matchesPlatform = app.platforms && app.platforms.includes("windows");
      } else if (selectedPlatform === "linux") {
        matchesPlatform = app.platforms && app.platforms.includes("linux");
      }

      return matchesSearch && matchesCat && matchesPlatform;
    });
  }, [apps, searchQuery, selectedCategory, selectedPlatform]);

  const recommendedApp = apps.find((a) => a.id === classification?.recommended_app_id);

  // Etiquetas verificables del catalogo. "NUEVA" y "ACTUALIZADA" se retiraron:
  // eran valores estaticos que no comparaban la version instalada, asi que no
  // afirmaban nada comprobable. Todo estado sin etiqueta verificable se
  // muestra sin badge en lugar de inventar uno.
  const CATALOG_BADGE_CLASS: Record<string, string> = {
    BETA: "badge-beta",
    EXPERIMENTAL: "badge-experimental",
    PROXIMAMENTE: "badge-proximamente",
    INTERNO: "badge-interno",
    DISPONIBLE: "badge-disponible",
  };

  const getStatusBadgeClass = (status: string) => CATALOG_BADGE_CLASS[status] ?? null;

  // Una app INTERNO esta en desarrollo y no es publica: se comporta igual que
  // una PLEAMENTE (no se puede lanzar todavia).
  const isUpcomingStatus = (status: string) =>
    status === "PROXIMAMENTE" || status === "INTERNO";

  const getCardActionText = (app: AppTarget) => {
    if (isUpcomingStatus(app.status)) return "Próximamente";
    const hasInput = Boolean(inputText.trim());
    const isAndroidNative = app.platforms?.includes("android");
    const isPcOnly = !isAndroidNative && !app.is_web_app;

    if (isMobile) {
      if (app.is_web_app) {
        return hasInput ? "🌐 Despachar Web" : "🌐 Abrir Web";
      }
      if (isPcOnly) {
        return hasInput ? "🖥️ Enviar a PC" : "🖥️ Abrir en PC";
      }
      return hasInput ? "📱 Despachar" : "📱 Abrir App";
    } else {
      if (selectedDevice === "android_phone") {
        if (isAndroidNative) {
          return hasInput ? "📱 Enviar a Móvil" : "📱 Abrir en Móvil";
        }
      }
      if (app.is_web_app) {
        return hasInput ? "🌐 Abrir Portal" : "🌐 Visitar";
      }
      return hasInput ? "🚀 Enviar" : "⚡ Lanzar";
    }
  };

  return (
    <div className="synapse-container">
      {/* Header */}
      <header className="synapse-header">
        <div className="header-brand">
          <div className="brand-logo">
            <img
              src="/assets/branding/icons/icon.webp"
              alt="Synapse"
              className="brand-logo-img"
              onError={(e) => {
                const target = e.currentTarget;
                if (!target.src.endsWith(".png")) {
                  target.src = "/assets/branding/icons/icon.png";
                  return;
                }
                target.style.display = "none";
                if (target.parentElement) {
                  target.parentElement.innerText = "⚡";
                }
              }}
            />
          </div>
          <div>
            <span className="launchpad-tag">ORQUESTADOR DEL ECOSISTEMA</span>
            <h1 className="brand-title">Synapse</h1>
            <p className="brand-subtitle">Tus dispositivos y aplicaciones, conectados.</p>
          </div>
        </div>

        <div className="header-actions">
          {pendingUpdate && (
            <button
              type="button"
              className="header-update-badge"
              onClick={() => setShowUpdateModal(true)}
            >
              v{pendingUpdate.latest_version} disponible
            </button>
          )}

          <button
            type="button"
            className="mcp-trigger-btn"
            aria-label="Estado del puente MCP"
            onClick={() => setIsMcpOpen(true)}
          >
            <span className="mcp-trigger-icon" aria-hidden="true">🔌</span>
            <span className="mcp-trigger-label">MCP</span>
          </button>

          <button
            type="button"
            className="about-trigger-btn"
            aria-label="Acerca de Synapse"
            onClick={() => openSettingsAt("about")}
          >
            <span aria-hidden="true">ℹ️</span>
          </button>

          <button
            type="button"
            className="settings-trigger-btn"
            aria-label="Ajustes de Synapse"
            onClick={() => setIsSettingsOpen(true)}
          >
            <span aria-hidden="true">⚙️</span>
          </button>
        </div>
      </header>

      <main className="synapse-main">

      {/* Target Device Switcher + Smart Input & Dispatch Area (una sola fila) */}
      <section className="dispatch-card">
        <div className="target-bar">
          <div className="input-group">
            <input
              type="text"
              className="synapse-input"
              placeholder="Pega un enlace, archivo o texto para enrutar..."
              value={inputText}
              onChange={(e) => setInputText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleDispatch();
              }}
            />
            <button
              type="button"
              className="dispatch-btn"
              disabled={!inputText.trim() || isDispatching}
              onClick={() => handleDispatch()}
            >
              {isDispatching ? "Enviando..." : "Despachar 🚀"}
            </button>
          </div>

          <div className="device-pills" role="group" aria-label="Dispositivo destino">
            <span className="sr-only">Dispositivo Destino:</span>
            {devices.map((dev) => (
              <button
                type="button"
                key={dev.id}
                aria-pressed={selectedDevice === dev.id}
                className={`device-pill ${selectedDevice === dev.id ? "active" : ""}`}
                onClick={() => handleDeviceChange(dev.id)}
              >
                <span aria-hidden="true">{dev.device_type === "mobile" ? "📱" : "💻"}</span>
                <span>{dev.name}</span>
              </button>
            ))}
          </div>
        </div>

        {/* Dynamic Recommendation Banner */}
        {classification && recommendedApp && (
          <div className="recommendation-banner" style={{ borderLeftColor: recommendedApp.accent_color }}>
            <div className="rec-info">
              <span className="rec-badge">
                <span
                  className="rec-dot"
                  aria-hidden="true"
                  style={{ backgroundColor: recommendedApp.accent_color }}
                />
                {recommendedApp.name}
              </span>
              <span className="rec-reason">{classification.reason}</span>
            </div>
            <button
              type="button"
              className="rec-action-btn"
              onClick={() => handleDispatch(recommendedApp.id)}
            >
              Enviar a {recommendedApp.name}
            </button>
          </div>
        )}

        {/* Status Toast */}
        {statusMessage && (
          <div className={`status-toast ${statusMessage.type}`} role="status" aria-live="polite">
            <span aria-hidden="true">
              {statusMessage.type === "success" && "✅ "}
              {statusMessage.type === "error" && "❌ "}
              {statusMessage.type === "info" && "ℹ️ "}
            </span>
            {statusMessage.text}
          </div>
        )}
      </section>

      {/* Catalog Search & Category Filters */}
      <section className="catalog-toolbar">
        <div className="toolbar-top-row">
          <div className="category-pills">
            {categories.map((cat) => (
              <button
                key={cat}
                className={`cat-pill ${selectedCategory === cat ? "active" : ""}`}
                onClick={() => setSelectedCategory(cat)}
              >
                {cat}
              </button>
            ))}
          </div>

          <div className="search-box">
            <input
              type="text"
              className="search-input"
              placeholder="🔍 Buscar aplicación..."
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
        </div>

        {/* Platform Sub-Filters */}
        <div className="platform-pills">
          <span className="platform-filter-label">S.O. Compatible:</span>
          {platformsList.map((p) => (
            <button
              key={p.id}
              className={`platform-pill ${selectedPlatform === p.id ? "active" : ""}`}
              onClick={() => setSelectedPlatform(p.id)}
            >
              <span>{p.icon}</span>
              <span>{p.label}</span>
            </button>
          ))}
        </div>
      </section>

      {/* Grid de Aplicaciones Satélite (2 cols en móvil, 4 a 6 cols en PC) */}
      <section className="apps-section">
        {filteredApps.length === 0 ? (
          <div className="empty-apps-state">
            <span className="empty-icon">🔍</span>
            <h3>No se encontraron aplicaciones</h3>
            <p>Prueba seleccionando otro S.O. o cambiando la categoría activa.</p>
            <button
              className="empty-reset-btn"
              onClick={() => {
                setSelectedPlatform(isMobile ? "android" : "windows");
                setSelectedCategory("Aplicaciones");
                setSearchQuery("");
              }}
            >
              Restablecer Filtros
            </button>
          </div>
        ) : (
          <div className="apps-grid">
            {filteredApps.map((app) => {
              const isRec = classification?.recommended_app_id === app.id;
              const isUpcoming = isUpcomingStatus(app.status);
              const hasValidImage = app.icon_path && !failedIcons[app.id];
              const connection = appConnections[app.id];

              return (
                <div
                  key={app.id}
                  className={`app-card ${isRec ? "card-highlighted" : ""} ${isUpcoming ? "card-upcoming" : ""}`}
                  style={{ "--card-accent": app.accent_color } as React.CSSProperties}
                  onClick={() => {
                    if (!isUpcoming) handleDispatch(app.id);
                  }}
                >
                  <div className="app-card-top">
                    <div
                      className="app-icon-wrap"
                      style={{
                        borderColor: !hasValidImage ? app.accent_color : undefined,
                        background: !hasValidImage
                          ? `linear-gradient(135deg, ${app.accent_color}22, ${app.accent_color}44)`
                          : undefined,
                      }}
                    >
                      {hasValidImage ? (
                        <img
                          src={app.icon_path}
                          alt={app.name}
                          className="app-icon-img"
                          onError={() => {
                            setFailedIcons((prev) => ({ ...prev, [app.id]: true }));
                          }}
                        />
                      ) : (
                        <span className="app-icon-emoji">{app.icon_emoji || "⚡"}</span>
                      )}
                    </div>
                    
                    <div className="badges-stack">
                      {app.is_web_app ? (
                        <span className="platform-os-badge badge-web">🌐 WEB</span>
                      ) : app.platforms?.includes("android") && app.platforms?.includes("windows") ? (
                        <span className="platform-os-badge badge-hybrid">📱/🖥️ HÍBRIDO</span>
                      ) : app.platforms?.includes("android") ? (
                        <span className="platform-os-badge badge-android">📱 ANDROID</span>
                      ) : (
                        <span className="platform-os-badge badge-pc">🖥️ PC SOLO</span>
                      )}
                      {getStatusBadgeClass(app.status) && (
                        <span className={`status-badge ${getStatusBadgeClass(app.status)}`}>
                          {app.status}
                        </span>
                      )}
                      {app.status === "INTERNO" && (
                        <span className="status-badge badge-proximamente">PRÓXIMAMENTE</span>
                      )}
                      {connection?.connected ? (
                        <span
                          className={`status-badge ${connection.mcpTools ? "badge-mcp" : "badge-linked"}`}
                          title={describeConnection(connection)}
                        >
                          {connection.mcpTools ? "🔌 MCP" : "🔗 EN LÍNEA"}
                        </span>
                      ) : null}
                    </div>
                  </div>

                  <h3 className="app-name">{app.name}</h3>
                  <p className="app-desc">{app.description}</p>

                  <div className="app-footer">
                    <div className="app-platforms-tag">
                      {app.platforms?.includes("windows") && <span title="Windows">🪟</span>}
                      {app.platforms?.includes("android") && <span title="Android">📱</span>}
                      {app.platforms?.includes("linux") && <span title="Linux">🐧</span>}
                      {app.platforms?.includes("web") && <span title="Web">🌐</span>}
                    </div>

                    <button
                      className="card-dispatch-btn"
                      disabled={isUpcoming}
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDispatch(app.id);
                      }}
                    >
                      {getCardActionText(app)}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
      </main>

      {/* Panel de estado del MCP */}
      <McpStatusPanel
        isOpen={isMcpOpen}
        isMobile={isMobile}
        onClose={() => setIsMcpOpen(false)}
      />

      {/* Settings Modal */}
      <ModalDialog
        isOpen={isSettingsOpen}
        onClose={() => setIsSettingsOpen(false)}
        labelledBy="settings-title"
        className={`settings-modal-shell ${isMobile ? "native-modal-mobile" : ""}`}
      >
        <div className={`modal-content settings-modal ${isMobile ? "settings-mobile-content" : ""}`}>
          <div className="modal-header">
            <div className="modal-header-title">
              <span className="modal-icon" aria-hidden="true">⚙️</span>
              <h2 id="settings-title">{isMobile ? "Ajustes" : "Ajustes de Synapse"}</h2>
            </div>
            <button
              type="button"
              className="modal-close-btn"
              aria-label="Cerrar ajustes"
              onClick={() => setIsSettingsOpen(false)}
            >
              ✕
            </button>
          </div>

          <nav className="settings-tabs" aria-label="Secciones de ajustes">
            {(
              [
                ["connections", "Conexiones"],
                ["appearance", "Apariencia"],
                ["general", "General"],
                ["about", "Acerca de"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                aria-pressed={settingsTab === id}
                className={settingsTab === id ? "active" : ""}
                onClick={() => setSettingsTab(id)}
              >
                {label}
              </button>
            ))}
          </nav>

          <div className={`modal-body settings-body settings-tab-${settingsTab}`}>
            {settingsTab === "connections" && (
              <>
                <GalleryConnectionSettings isMobile={isMobile} />
                <div className="setting-lan-box">
                  <PcQrConnection isMobile={isMobile} onConnected={handlePcIpChange}>
                    <div className="setting-info">
                      <span className="setting-title">💻 Dirección IP de la PC (LAN)</span>
                      <span className="setting-desc">
                        Permite enviar descargas desde el teléfono hacia Gallery-DL y Luna Fetch ejecutándose en la PC ({pcIp}:49295 / 18274).
                      </span>
                    </div>
                    <div className="lan-ip-control-row">
                      <input
                        type="text"
                        className="lan-ip-input"
                        value={pcIp}
                        aria-label="Dirección IP de la PC"
                        placeholder="192.168.1.121"
                        onChange={(e) => handlePcIpChange(e.target.value)}
                      />
                      <button
                        type="button"
                        className={`lan-ping-btn ${pingStatus}`}
                        disabled={pingStatus === "testing"}
                        onClick={testPcConnection}
                      >
                        {pingStatus === "testing"
                          ? "⏳ Conectando..."
                          : pingStatus === "ok"
                          ? "✅ Conectado"
                          : pingStatus === "fail"
                          ? "❌ Sin conexión"
                          : "Probar conexión"}
                      </button>
                    </div>
                  </PcQrConnection>
                </div>
              </>
            )}

            {settingsTab === "appearance" && (
              <section className="settings-appearance" aria-label="Apariencia de Synapse">
                <div className="appearance-block">
                  <div className="appearance-block-header">
                    <span className="setting-title">Tema</span>
                    <span className="setting-desc">
                      Elige entre el tema común del ecosistema o la paleta clásica de Synapse.
                    </span>
                  </div>
                  <div className="theme-family-grid" role="group" aria-label="Tema">
                    {THEME_FAMILIES.map((option) => {
                      const effective = theme === "system" ? systemMode : theme;
                      const preview = option.swatches[effective];
                      const isSelected = themeFamily === option.id;
                      return (
                        <button
                          key={option.id}
                          type="button"
                          aria-pressed={isSelected}
                          className={`theme-family-card ${isSelected ? "active" : ""}`}
                          onClick={() => setThemeFamily(option.id)}
                        >
                          <div className="theme-swatch-row" aria-hidden="true">
                            <span
                              className="theme-swatch"
                              style={{ backgroundColor: preview.background }}
                            />
                            <span
                              className="theme-swatch"
                              style={{ backgroundColor: preview.surface }}
                            />
                            <span
                              className="theme-swatch"
                              style={{ backgroundColor: preview.accent }}
                            />
                          </div>
                          <div className="theme-family-meta">
                            <div className="theme-family-title-row">
                              <span className="theme-family-name">{option.name}</span>
                              {option.id === "aurora" && (
                                <span className="theme-accent-tag">{option.accentName}</span>
                              )}
                            </div>
                            <span className="theme-family-desc">{option.description}</span>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="setting-row appearance-mode-row">
                  <div className="setting-info">
                    <span className="setting-title">Modo</span>
                    <span className="setting-desc">
                      Sigue la apariencia del sistema o fija claro u oscuro.
                    </span>
                  </div>
                  <div className="mode-selector" role="group" aria-label="Modo de color">
                    <button
                      type="button"
                      aria-pressed={theme === "system"}
                      className={`mode-option-btn ${theme === "system" ? "active" : ""}`}
                      onClick={() => setTheme("system")}
                    >
                      Sistema ({systemMode === "dark" ? "Oscuro" : "Claro"})
                    </button>
                    <button
                      type="button"
                      aria-pressed={theme === "dark"}
                      className={`mode-option-btn ${theme === "dark" ? "active" : ""}`}
                      onClick={() => setTheme("dark")}
                    >
                      Oscuro
                    </button>
                    <button
                      type="button"
                      aria-pressed={theme === "light"}
                      className={`mode-option-btn ${theme === "light" ? "active" : ""}`}
                      onClick={() => setTheme("light")}
                    >
                      Claro
                    </button>
                  </div>
                </div>
              </section>
            )}

            {settingsTab === "general" && (
              <section className="settings-general" aria-label="Preferencias del dispositivo">
                {!isMobile ? (
                  <>
                    <label className="setting-row">
                      <div className="setting-info">
                        <span className="setting-title">Iniciar con Windows</span>
                        <span className="setting-desc">
                          Abre Synapse automáticamente al iniciar el sistema operativo.
                        </span>
                      </div>
                      <span className="toggle-switch">
                        <input
                          type="checkbox"
                          checked={settings.autostart}
                          onChange={handleToggleAutostart}
                        />
                        <span className="toggle-slider" aria-hidden="true"></span>
                      </span>
                    </label>

                    <label className="setting-row">
                      <div className="setting-info">
                        <span className="setting-title">Minimizar a la bandeja al cerrar</span>
                        <span className="setting-desc">
                          Mantiene Synapse activo en segundo plano para responder al enrutamiento.
                        </span>
                      </div>
                      <span className="toggle-switch">
                        <input
                          type="checkbox"
                          checked={settings.minimize_to_tray}
                          onChange={handleToggleMinimizeToTray}
                        />
                        <span className="toggle-slider" aria-hidden="true"></span>
                      </span>
                    </label>
                  </>
                ) : (
                  <>
                    <label className="setting-row">
                      <div className="setting-info">
                        <span className="setting-title">Mantener en segundo plano</span>
                        <span className="setting-desc">
                          Mantiene activo el servicio de recepción y enrutamiento en Android.
                        </span>
                      </div>
                      <span className="toggle-switch">
                        <input
                          type="checkbox"
                          checked={androidBgResident}
                          onChange={() => setAndroidBgResident(!androidBgResident)}
                        />
                        <span className="toggle-slider" aria-hidden="true"></span>
                      </span>
                    </label>

                    <label className="setting-row">
                      <div className="setting-info">
                        <span className="setting-title">Iniciar con el dispositivo</span>
                        <span className="setting-desc">
                          Abre Synapse automáticamente al encender tu teléfono.
                        </span>
                      </div>
                      <span className="toggle-switch">
                        <input
                          type="checkbox"
                          checked={androidAutoBoot}
                          onChange={() => setAndroidAutoBoot(!androidAutoBoot)}
                        />
                        <span className="toggle-slider" aria-hidden="true"></span>
                      </span>
                    </label>
                  </>
                )}

                <div className="setting-row setting-row-static">
                  <div className="setting-info">
                    <span className="setting-title">Red local</span>
                    <span className="setting-desc">
                      Conecta tus dispositivos cuando comparten la misma red.
                    </span>
                  </div>
                  <span className="network-label">LAN</span>
                </div>
              </section>
            )}

            {settingsTab === "about" && (
              <AboutView
                isCheckingUpdates={isCheckingUpdates}
                hasPendingUpdate={Boolean(pendingUpdate)}
                latestVersion={pendingUpdate?.latest_version}
                onCheckUpdates={handleManualUpdateCheck}
                onOpenPendingUpdate={() => {
                  setIsSettingsOpen(false);
                  setShowUpdateModal(true);
                }}
              />
            )}
          </div>
        </div>
      </ModalDialog>

      {/* Toast Flotante Centrado Superior (Core-Docs Req #2 & #7) */}
      {toastMessage && (
        <Toast
          message={toastMessage}
          type={toastType}
          durationMs={4000}
          onClose={() => setToastMessage(null)}
        />
      )}

      {/* Modal Central Interactivo de Actualización (Core-Docs Req #4) */}
      {showUpdateModal && pendingUpdate && (
        <UpdateModalDialog
          update={pendingUpdate}
          isMobile={isMobile}
          onClose={() => setShowUpdateModal(false)}
        />
      )}
    </div>
  );
}
