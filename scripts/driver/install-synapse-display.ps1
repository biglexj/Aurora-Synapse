<#
.SYNOPSIS
    Instala y configura el monitor virtual offline de Synapse (Virtual Display Driver IddCx firmado).
.DESCRIPTION
    Instala el driver UMDF 2 / IddCx firmado (MttVDD / SignPath Foundation) en C:\VirtualDisplayDriver
    sin requerir modo de prueba (Test Signing) ni conexión a internet una vez empaquetado.
    Configura resoluciones nativas de teléfonos (2712x1220, 2560x1152, 2400x1080, 2340x1080, 1920x1080)
    a 60/90/120 Hz para que Synapse adapte automáticamente el monitor al teléfono conectado.
#>

[CmdletBinding()]
param(
    [string]$SourceDir,
    [string]$InstallDir = "C:\VirtualDisplayDriver"
)

$ErrorActionPreference = "Stop"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Solicitando permisos de Administrador para instalar el monitor virtual de Synapse..." -ForegroundColor Yellow
    $argList = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($SourceDir) { $argList += " -SourceDir `"$SourceDir`"" }
    if ($InstallDir -ne "C:\VirtualDisplayDriver") { $argList += " -InstallDir `"$InstallDir`"" }
    Start-Process powershell -Verb RunAs -ArgumentList $argList -Wait
    exit $LASTEXITCODE
}

if (-not $SourceDir) {
    $SourceDir = Join-Path $PSScriptRoot "vdd"
}

New-Item -ItemType Directory -Path $SourceDir -Force | Out-Null
New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

$required = @("MttVDD.inf", "MttVDD.cat", "MttVDD.dll")
$missing = $required | Where-Object { -not (Test-Path (Join-Path $SourceDir $_)) }
if ($missing.Count -gt 0) {
    Write-Host "Descargando Virtual Display Driver firmado (VirtualDrivers/Virtual-Display-Driver)..." -ForegroundColor Cyan
    $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/VirtualDrivers/Virtual-Display-Driver/releases/latest" -Headers @{ "User-Agent" = "Synapse" } -TimeoutSec 30
    $asset = $rel.assets | Where-Object { $_.name -eq "VirtualDisplayDriver-x64.Driver.Only.zip" } | Select-Object -First 1
    if (-not $asset) {
        throw "No se encontró el paquete x64 de Virtual Display Driver en GitHub."
    }
    $zipPath = Join-Path $env:TEMP "Synapse-VDD-x64.zip"
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $zipPath -UseBasicParsing -TimeoutSec 60
    Expand-Archive -Path $zipPath -DestinationPath $SourceDir -Force
    Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
}

foreach ($file in $required) {
    $src = Join-Path $SourceDir $file
    if (-not (Test-Path $src)) {
        throw "Falta archivo requerido del driver: $src"
    }
    Copy-Item -LiteralPath $src -Destination (Join-Path $InstallDir $file) -Force
}

$xmlPath = Join-Path $InstallDir "vdd_settings.xml"
$xmlContent = @'
<?xml version='1.0' encoding='utf-8'?>
<vdd_settings>
    <monitors>
        <count>1</count>
    </monitors>

    <gpu>
        <friendlyname>default</friendlyname>
    </gpu>

    <global>
        <g_refresh_rate>60</g_refresh_rate>
        <g_refresh_rate>90</g_refresh_rate>
        <g_refresh_rate>120</g_refresh_rate>
    </global>

    <resolutions>
        <resolution>
            <width>2712</width>
            <height>1220</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>2560</width>
            <height>1152</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>2400</width>
            <height>1080</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>2340</width>
            <height>1080</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>2160</width>
            <height>1080</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>1920</width>
            <height>1080</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>1600</width>
            <height>900</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
        <resolution>
            <width>1280</width>
            <height>720</height>
            <refresh_rate>60</refresh_rate>
        </resolution>
    </resolutions>

    <logging>
        <SendLogsThroughPipe>false</SendLogsThroughPipe>
        <logging>false</logging>
        <debuglogging>false</debuglogging>
    </logging>

    <colour>
        <SDR10bit>false</SDR10bit>
        <HDRPlus>false</HDRPlus>
        <ColourFormat>RGB</ColourFormat>
    </colour>

    <cursor>
        <HardwareCursor>true</HardwareCursor>
        <CursorMaxX>128</CursorMaxX>
        <CursorMaxY>128</CursorMaxY>
        <AlphaCursorSupport>true</AlphaCursorSupport>
        <XorCursorSupportLevel>2</XorCursorSupportLevel>
    </cursor>

    <edid>
        <CustomEdid>false</CustomEdid>
        <CustomDisplayId>false</CustomDisplayId>
        <PreventSpoof>false</PreventSpoof>
        <EdidCeaOverride>false</EdidCeaOverride>
    </edid>

    <iddcx>
        <D3D12SwapChain>true</D3D12SwapChain>
        <VirtualI2c>false</VirtualI2c>
        <StaticDesktopReencodeFrameCount>0</StaticDesktopReencodeFrameCount>
    </iddcx>
</vdd_settings>
'@
Set-Content -LiteralPath $xmlPath -Value $xmlContent -Encoding UTF8
& icacls.exe $xmlPath /grant "*S-1-5-32-545:(M)" /Q | Out-Null

$csharp = @'
using System;
using System.Runtime.InteropServices;

public static class SynapseVddInstaller {
    private static readonly Guid GUID_DEVCLASS_DISPLAY = new Guid("4d36e968-e325-11ce-bfc1-08002be10318");
    private const uint SPDRP_HARDWAREID = 0x00000001;
    private const uint DIF_REGISTERDEVICE = 0x00000019;
    private const uint DICD_GENERATE_ID = 0x00000001;
    private const uint INSTALLFLAG_FORCE = 0x00000001;

    [StructLayout(LayoutKind.Sequential)]
    private struct SP_DEVINFO_DATA {
        public uint cbSize;
        public Guid ClassGuid;
        public uint DevInst;
        public IntPtr Reserved;
    }

    [DllImport("setupapi.dll", SetLastError = true)]
    private static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid ClassGuid, IntPtr hwndParent);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool SetupDiCreateDeviceInfoW(
        IntPtr DeviceInfoSet,
        string DeviceName,
        ref Guid ClassGuid,
        string DeviceDescription,
        IntPtr hwndParent,
        uint CreationFlags,
        ref SP_DEVINFO_DATA DeviceInfoData
    );

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool SetupDiSetDeviceRegistryPropertyW(
        IntPtr DeviceInfoSet,
        ref SP_DEVINFO_DATA DeviceInfoData,
        uint Property,
        byte[] PropertyBuffer,
        uint PropertyBufferSize
    );

    [DllImport("setupapi.dll", SetLastError = true)]
    private static extern bool SetupDiCallClassInstaller(
        uint InstallFunction,
        IntPtr DeviceInfoSet,
        ref SP_DEVINFO_DATA DeviceInfoData
    );

    [DllImport("setupapi.dll", SetLastError = true)]
    private static extern bool SetupDiDestroyDeviceInfoList(IntPtr DeviceInfoSet);

    [DllImport("newdev.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool UpdateDriverForPlugAndPlayDevicesW(
        IntPtr hwndParent,
        string HardwareId,
        string FullInfPath,
        uint InstallFlags,
        out bool bRebootRequired
    );

    public static int CreateRootDeviceAndInstall(string hwId, string infPath, bool createNode) {
        if (createNode) {
            Guid cls = GUID_DEVCLASS_DISPLAY;
            IntPtr devInfoSet = SetupDiCreateDeviceInfoList(ref cls, IntPtr.Zero);
            if (devInfoSet == new IntPtr(-1)) return Marshal.GetLastWin32Error();
            try {
                var devInfoData = new SP_DEVINFO_DATA { cbSize = (uint)Marshal.SizeOf(typeof(SP_DEVINFO_DATA)) };
                if (!SetupDiCreateDeviceInfoW(devInfoSet, "Display", ref cls, "Synapse Virtual Display", IntPtr.Zero, DICD_GENERATE_ID, ref devInfoData)) {
                    return Marshal.GetLastWin32Error();
                }
                // REG_MULTI_SZ: hwId + "\0\0"
                byte[] hwBytes = System.Text.Encoding.Unicode.GetBytes(hwId + "\0\0");
                if (!SetupDiSetDeviceRegistryPropertyW(devInfoSet, ref devInfoData, SPDRP_HARDWAREID, hwBytes, (uint)hwBytes.Length)) {
                    return Marshal.GetLastWin32Error();
                }
                if (!SetupDiCallClassInstaller(DIF_REGISTERDEVICE, devInfoSet, ref devInfoData)) {
                    return Marshal.GetLastWin32Error();
                }
            } finally {
                SetupDiDestroyDeviceInfoList(devInfoSet);
            }
        }

        bool reboot;
        if (!UpdateDriverForPlugAndPlayDevicesW(IntPtr.Zero, hwId, infPath, INSTALLFLAG_FORCE, out reboot)) {
            return Marshal.GetLastWin32Error();
        }
        return 0;
    }
}
'@

Add-Type -TypeDefinition $csharp -ErrorAction Stop

$infFull = Join-Path $InstallDir "MttVDD.inf"
Write-Host "Registrando driver firmado en el almacén de Windows (pnputil)..." -ForegroundColor Cyan
& pnputil.exe /add-driver $infFull /install | Out-Host

$existing = Get-PnpDevice -Class Display -ErrorAction SilentlyContinue | Where-Object {
    $_.InstanceId -like "ROOT\DISPLAY\*" -and ($_.FriendlyName -like "*Virtual Display*" -or $_.HardwareID -contains "Root\MttVDD")
} | Select-Object -First 1

$createNode = ($null -eq $existing)
Write-Host "Instalando dispositivo Root\MttVDD (nuevo nodo: $createNode)..." -ForegroundColor Cyan
$rc = [SynapseVddInstaller]::CreateRootDeviceAndInstall("Root\MttVDD", $infFull, $createNode)
if ($rc -ne 0) {
    throw "UpdateDriverForPlugAndPlayDevicesW devolvió error Win32 $rc."
}

if (-not $createNode) {
    Write-Host "Reiniciando monitor virtual para aplicar vdd_settings.xml..." -ForegroundColor Cyan
    Disable-PnpDevice -InstanceId $existing.InstanceId -Confirm:$false -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
    Enable-PnpDevice -InstanceId $existing.InstanceId -Confirm:$false -ErrorAction SilentlyContinue
}

Start-Sleep -Seconds 2
$vdd = Get-PnpDevice -Class Display -Status OK -ErrorAction SilentlyContinue | Where-Object { $_.FriendlyName -like "*Virtual Display*" } | Select-Object -First 1
if ($vdd) {
    Write-Host "Monitor virtual Synapse activo: $($vdd.FriendlyName) ($($vdd.InstanceId))" -ForegroundColor Green
} else {
    Write-Host "Driver instalado. Verifica en Configuración -> Pantalla." -ForegroundColor Yellow
}
