#!/usr/bin/env bun
import { publishRelease } from "../../Scripts/releases/aurora-publisher.ts";
import { syncLocalRelease } from "../../Scripts/releases/sync-local-release.ts";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, statSync } from "node:fs";
import { resolve, join } from "node:path";

const root = resolve(import.meta.dir, "..");

function readCargoVersion(): string {
    const toml = readFileSync(join(root, "Cargo.toml"), "utf-8");
    const match = /^version\s*=\s*"([^"]+)"/m.exec(toml);
    return match?.[1] ?? "2.0.0";
}

function sha256(filePath: string): string {
    const buffer = readFileSync(filePath);
    return createHash("sha256").update(buffer).digest("hex");
}

function runCmdSync(cmd: string[], cwd = root): { stdout: string; stderr: string; code: number } {
    const res = Bun.spawnSync(cmd, { cwd, stdout: "pipe", stderr: "pipe" });
    return {
        stdout: res.stdout.toString().trim(),
        stderr: res.stderr.toString().trim(),
        code: res.exitCode ?? 0,
    };
}

async function runCmdInherit(cmd: string[]): Promise<number> {
    const child = Bun.spawn(cmd, { cwd: root, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
    return (await child.exited) ?? 0;
}

const appVersion = readCargoVersion();
const appName = "Synapse";
const repository = "biglexj/Aurora-Synapse";

const help = `Synapse (Rust + GPUI): mise <dev|build|check|test|release|publish> [opciones]
  dev      Ejecutar en modo desarrollo (cargo run).
  build    Compilar binario nativo en modo release (cargo build --release).
  check    Verificar código Rust con cargo check y clippy.
  test     Ejecutar las pruebas unitarias de Rust (cargo test --lib).
  release  Generar instalador Inno Setup y SHA256SUMS.txt en release/.
  publish  [github|all] Publicar en GitHub y sincronizar ficha en Aurora (requiere autorización explícita).
  --plan   Mostrar los comandos o el plan sin ejecutar acciones ni escribir.
  --check  Para publish: verificar requisitos locales y remotos sin escribir.
`;

function assertKnownOptions(args: string[], allowed: string[]): void {
    for (const arg of args) {
        if (arg.startsWith("-") && !allowed.includes(arg)) {
            throw new Error(`Opción desconocida: ${arg}. Opciones admitidas: ${allowed.join(", ")}.`);
        }
    }
}

async function handlePublish(args: string[]): Promise<number> {
    assertKnownOptions(args, ["--plan", "--check"]);
    const isPlan = args.includes("--plan");
    const isCheck = args.includes("--check");
    const positional = args.filter((arg) => !arg.startsWith("-"));
    const channel = positional[0] ?? "all";

    if (!["all", "github"].includes(channel)) {
        throw new Error(`Canal desconocido: ${channel}. Usa 'github' o 'all'.`);
    }

    const effectiveChannels = channel === "github"
        ? ["GitHub Releases"]
        : ["GitHub Releases", "Biglex J web (biglexj.com)"];

    console.log(`\n=== Publicación: ${appName} v${appVersion} ===`);
    console.log(`Repositorio : ${repository}`);
    console.log(`Canales     : ${effectiveChannels.join(" + ")}`);

    if (isPlan) {
        console.log("\n[Plan de publicación]");
        console.log("1. Verificar que el repositorio esté en rama limpia y commit en remoto.");
        console.log(`2. Comprobar instalador local: release/Synapse-Setup-${appVersion}.exe y SHA256SUMS.txt.`);
        console.log("3. Validar RELEASE_MESSAGE.md (notas de versión públicas sin secretos).");
        console.log(`4. Crear tag git v${appVersion} y GitHub Release vía gh.`);
        if (channel === "all") {
            console.log("5. Sincronizar metadatos y enlace de descarga en Aurora (https://www.biglexj.com).");
        } else {
            console.log("5. Sincronización con Aurora omitida (canal explícito: github).");
        }
        return 0;
    }

    if (isCheck) {
        let hasErrors = false;
        const gitStatus = runCmdSync(["git", "status", "--porcelain"]);
        console.log(gitStatus.stdout ? "⚠️  Cambios locales sin confirmar." : "✅ Árbol Git limpio.");

        const tagCheck = runCmdSync(["git", "tag", "-l", `v${appVersion}`]);
        console.log(
            tagCheck.stdout.includes(`v${appVersion}`)
                ? `⚠️  El tag v${appVersion} ya existe localmente.`
                : `✅ Tag v${appVersion} libre localmente.`,
        );

        const installerName = `Synapse-Setup-${appVersion}.exe`;
        const installerPath = join(root, "release", installerName);
        if (existsSync(installerPath)) {
            const st = statSync(installerPath);
            console.log(`✅ Instalador presente: ${installerName} (${(st.size / 1024 / 1024).toFixed(2)} MB)`);
            console.log(`   SHA-256: ${sha256(installerPath)}`);
        } else {
            console.warn(`❌ Instalador no encontrado en release/${installerName}.`);
            hasErrors = true;
        }
        return hasErrors ? 1 : 0;
    }

    console.error("\n❌ Publicación bloqueada: requiere autorización explícita.");
    return 1;
}

export async function main(args = Bun.argv.slice(2)): Promise<number> {
    const [action, ...rest] = args;
    if (!action || action === "--help" || rest.includes("--help")) {
        console.log(help);
        return 0;
    }

    if (action === "publish") {
        assertKnownOptions(rest, ["--plan", "--check", "--confirm", "--yes"]);
    } else {
        assertKnownOptions(rest, ["--plan", "--locked", "--release"]);
        const positional = rest.filter((arg) => !arg.startsWith("-"));
        if (positional.some((arg) => ["tauri", "android"].includes(arg.toLowerCase()))) {
            throw new Error("La interfaz Tauri y el soporte Android se conservan en la rama v-tauri.");
        }
        if (positional.length > 0) {
            throw new Error(`La tarea "${action}" no admite argumentos posicionales: ${positional.join(", ")}.`);
        }
    }

    const isPlan = rest.includes("--plan");
    const locked = rest.includes("--locked") ? ["--locked"] : [];

    if (action === "dev") {
        const cmd = ["cargo", "run", ...locked];
        console.log(`dev ${appName}\nDirectorio: ${root}\nComando: ${cmd.join(" ")}`);
        return isPlan ? 0 : runCmdInherit(cmd);
    }

    if (action === "build") {
        const cmd = ["cargo", "build", "--release", ...locked];
        console.log(`build ${appName}\nDirectorio: ${root}\nComando: ${cmd.join(" ")}`);
        return isPlan ? 0 : runCmdInherit(cmd);
    }

    if (action === "check") {
        const cmd = ["cargo", "check", "--all-targets", ...locked];
        console.log(`check ${appName}\nDirectorio: ${root}\nComando: ${cmd.join(" ")}`);
        return isPlan ? 0 : runCmdInherit(cmd);
    }

    if (action === "test") {
        const cmd = ["cargo", "test", "--lib", ...locked];
        console.log(`test ${appName}\nDirectorio: ${root}\nComando: ${cmd.join(" ")}`);
        return isPlan ? 0 : runCmdInherit(cmd);
    }

    if (action === "release") {
        const psArgs = [
            "powershell.exe",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "./scripts/build/build-release.ps1",
            "-LocalOnly",
        ];
        console.log(`release ${appName}\nDirectorio: ${root}\nComando: ${psArgs.join(" ")}`);
        if (isPlan) return 0;
        const exitCode = await runCmdInherit(psArgs);
        if (exitCode === 0) syncLocalRelease(root);
        return exitCode;
    }

    if (action === "publish") {
        if (!rest.includes("--confirm") && !rest.includes("--yes")) {
            return handlePublish(rest);
        }
        return publishRelease({
            slug: "aurora-synapse",
            appName: "Synapse",
            repository: "biglexj/Aurora-Synapse",
            version: appVersion,
            projectRoot: root,
            primaryAssetPattern: new RegExp(`^Synapse-Setup-.*\\.exe$`, "i"),
            build: async (planOnly) => {
                const psArgs = [
                    "powershell.exe",
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    "./scripts/build/build-release.ps1",
                    "-LocalOnly",
                ];
                return planOnly ? 0 : runCmdInherit(psArgs);
            },
        }, rest);
    }

    throw new Error(`Acción desconocida: ${action}. Usa mise dev, mise build, mise check, mise test, mise release o mise publish.`);
}

if (import.meta.main) {
    const args = process.env.MISE_TASK_NAME
        ? [process.env.MISE_TASK_NAME, ...Bun.argv.slice(2)]
        : Bun.argv.slice(2);
    try {
        process.exit(await main(args));
    } catch (err: any) {
        console.error(err?.message ?? err);
        process.exit(1);
    }
}
