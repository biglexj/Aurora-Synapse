<#
.SYNOPSIS
    Configura e identifica un dispositivo de audio virtual dedicado "Synapse" en Windows.
.DESCRIPTION
    Sigue el mismo mecanismo oficial (IPropertyStore) usado por Prisma Audio Enhancer:
    no modifica Prisma Audio Enhancer, MIXLINE ni Voicemod. Permite instalar un cable
    virtual WHQL firmado (VB-Audio Virtual Cable en scripts\driver\x64) o renombrar un
    endpoint de VB-Audio / CABLE existente a "Synapse" (subtítulo "Synapse Audio Engine")
    tanto en Reproducción (Render) como en Grabación (Capture).
#>

[CmdletBinding()]
param(
    [string]$DriverDir,
    [string]$MatchName = "VB-Audio",
    [switch]$RenameOnly
)

$ErrorActionPreference = "Stop"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Solicitando permisos de Administrador para configurar audio virtual Synapse..." -ForegroundColor Yellow
    $argList = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($DriverDir) { $argList += " -DriverDir `"$DriverDir`"" }
    if ($MatchName -ne "VB-Audio") { $argList += " -MatchName `"$MatchName`"" }
    if ($RenameOnly) { $argList += " -RenameOnly" }
    Start-Process powershell -Verb RunAs -ArgumentList $argList -Wait
    exit $LASTEXITCODE
}

$csharp = @'
using System;
using System.Runtime.InteropServices;

[Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IPropertyStore {
    int GetCount(out uint cProps);
    int GetAt(uint iProp, out PROPERTYKEY pkey);
    int GetValue(ref PROPERTYKEY key, out PROPVARIANT pv);
    int SetValue(ref PROPERTYKEY key, ref PROPVARIANT pv);
    int Commit();
}

[StructLayout(LayoutKind.Sequential, Pack = 4)]
public struct PROPERTYKEY {
    public Guid fmtid;
    public uint pid;
}

[StructLayout(LayoutKind.Explicit)]
public struct PROPVARIANT {
    [FieldOffset(0)] public ushort vt;
    [FieldOffset(8)] public IntPtr pwszVal;
}

[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMDevice {
    int Activate(ref Guid id, int clsCtx, IntPtr activationParams, [MarshalAs(UnmanagedType.IUnknown)] out object interfacePointer);
    int OpenPropertyStore(int stgmAccess, out IPropertyStore properties);
    int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    int GetState(out int state);
}

[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMDeviceEnumerator {
    int EnumAudioEndpoints(int dataFlow, int stateMask, out IntPtr devices);
    int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
    int GetDevice(string pwstrId, out IMMDevice device);
}

[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
public class MMDeviceEnumeratorCom {}

public static class SynapseAudioPropertyHelper {
    public static bool RenameEndpoint(string devId, string friendlyName, string interfaceName) {
        try {
            var enumerator = (IMMDeviceEnumerator)new MMDeviceEnumeratorCom();
            IMMDevice dev;
            if (enumerator.GetDevice(devId, out dev) != 0) return false;

            IPropertyStore store;
            if (dev.OpenPropertyStore(1, out store) != 0) return false; // STGM_WRITE

            var pkeyFriendly = new PROPERTYKEY { fmtid = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 2 };
            var pvFriendly = new PROPVARIANT { vt = 31, pwszVal = Marshal.StringToCoTaskMemUni(friendlyName) };
            store.SetValue(ref pkeyFriendly, ref pvFriendly);

            var pkeyIface = new PROPERTYKEY { fmtid = new Guid("b3f8fa53-0004-438e-9003-51a46e139bfc"), pid = 6 };
            var pvIface = new PROPVARIANT { vt = 31, pwszVal = Marshal.StringToCoTaskMemUni(interfaceName) };
            store.SetValue(ref pkeyIface, ref pvIface);

            store.Commit();
            return true;
        } catch {
            return false;
        }
    }
}
'@
Add-Type -TypeDefinition $csharp -ErrorAction SilentlyContinue

if (-not $DriverDir) {
    $DriverDir = Join-Path $PSScriptRoot "x64"
}

if (-not $RenameOnly) {
    New-Item -ItemType Directory -Path $DriverDir -Force | Out-Null
    $setupExe = Get-ChildItem -LiteralPath $DriverDir -Filter "VBCABLE_Setup_x64.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    $inf = Get-ChildItem -LiteralPath $DriverDir -Filter "*.inf" -ErrorAction SilentlyContinue | Select-Object -First 1

    if (-not $setupExe -and -not $inf) {
        $zipUrl = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip"
        $zipPath = Join-Path $env:TEMP "VBCABLE_Driver_Pack45.zip"
        Write-Host "Descargando controlador virtual WHQL firmado (VB-Cable)..." -ForegroundColor Cyan
        Invoke-WebRequest -Uri $zipUrl -OutFile $zipPath -UseBasicParsing -TimeoutSec 60
        Write-Host "Extrayendo controlador en $DriverDir..." -ForegroundColor Cyan
        Expand-Archive -Path $zipPath -DestinationPath $DriverDir -Force
        Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
        $setupExe = Get-ChildItem -LiteralPath $DriverDir -Filter "VBCABLE_Setup_x64.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
        $inf = Get-ChildItem -LiteralPath $DriverDir -Filter "*.inf" -ErrorAction SilentlyContinue | Select-Object -First 1
    }

    if ($setupExe) {
        Write-Host "Instalando controlador virtual WHQL desde $($setupExe.FullName)..." -ForegroundColor Cyan
        Start-Process -FilePath $setupExe.FullName -ArgumentList "-i","-h" -WorkingDirectory $DriverDir -Wait
        Start-Sleep -Seconds 4
    } elseif ($inf) {
        Write-Host "Instalando INF firmado $($inf.FullName)..." -ForegroundColor Cyan
        & pnputil /add-driver $inf.FullName /install
        Start-Sleep -Seconds 4
    }
}

$protected = @("Prisma Audio Enhancer", "MIXLINE", "Realtek", "DM30", "Voicemod")
$renamed = 0

foreach ($flow in @(@{ Key = "Render"; Prefix = "{0.0.0.00000000}." }, @{ Key = "Capture"; Prefix = "{0.0.1.00000000}." })) {
    $regRoot = "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\$($flow.Key)"
    $lines = & reg query $regRoot /s /f $MatchName 2>&1
    $guids = New-Object System.Collections.Generic.HashSet[string]
    foreach ($line in $lines) {
        if ($line -match "MMDevices\\Audio\\$($flow.Key)\\(\{[a-fA-F0-9\-]+\})") {
            [void]$guids.Add($matches[1])
        }
    }
    foreach ($guid in $guids) {
        $propsKey = "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\$($flow.Key)\$guid\Properties"
        $joined = (Get-ItemProperty -Path $propsKey -ErrorAction SilentlyContinue | Out-String)
        if ($protected | Where-Object { $joined -match [regex]::Escape($_) }) {
            Write-Host "Omitiendo dispositivo protegido ($($flow.Key)): $guid" -ForegroundColor DarkGray
            continue
        }
        $devId = "$($flow.Prefix)$guid"
        $friendly = if ($flow.Key -eq "Capture") { "Synapse Microphone" } else { "Synapse" }
        if ([SynapseAudioPropertyHelper]::RenameEndpoint($devId, $friendly, "Synapse Audio Engine")) {
            Write-Host "Renombrado ($($flow.Key)): $friendly -> $guid" -ForegroundColor Green
            $renamed++
        }
    }
}

# Renombrar en Enum ROOT MEDIA solo hardware IDs de VB-Audio / VBAudio
$enumMedia = "Registry::HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Enum\ROOT\MEDIA"
if (Test-Path $enumMedia) {
    Get-ChildItem $enumMedia -ErrorAction SilentlyContinue | ForEach-Object {
        $props = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        $hwIds = ($props.HardwareID -join " ")
        $desc = "$($props.DeviceDesc) $($props.FriendlyName)"
        $isProtected = $protected | Where-Object { $desc -match [regex]::Escape($_) }
        if (-not $isProtected -and ($hwIds -match "VBAudio|VB-Audio" -or $desc -match "VB-Audio")) {
            $key = "HKLM\SYSTEM\CurrentControlSet\Enum\ROOT\MEDIA\" + $_.PSChildName
            & reg add $key /v "FriendlyName" /t REG_SZ /d "Synapse Audio Engine" /f 2>&1 | Out-Null
            & reg add $key /v "DeviceDesc" /t REG_SZ /d "Synapse Audio Engine" /f 2>&1 | Out-Null
        }
    }
}

if ($renamed -eq 0) {
    Write-Host ""
    Write-Host "No se encontraron endpoints que coincidan con '$MatchName'." -ForegroundColor Yellow
    Write-Host "Opciones:" -ForegroundColor White
    Write-Host "  1. Coloca VBCABLE_Setup_x64.exe (WHQL firmado) en: $DriverDir" -ForegroundColor Gray
    Write-Host "     y vuelve a ejecutar este script." -ForegroundColor Gray
    Write-Host "  2. O ejecuta con -RenameOnly -MatchName 'Voicemod' si prefieres renombrar un cable ya instalado." -ForegroundColor Gray
    exit 1
}

Write-Host ""
Write-Host "Listo: $renamed endpoint(s) configurados como 'Synapse' / 'Synapse Microphone' (Synapse Audio Engine)." -ForegroundColor Cyan
Write-Host "Synapse PC prioriza automaticamente cualquier dispositivo llamado 'Synapse'." -ForegroundColor Green
