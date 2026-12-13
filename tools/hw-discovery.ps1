<#
.SYNOPSIS
    Read-only hardware discovery for the Roland SH-201 on Windows.

.DESCRIPTION
    Reports whether the SH-201 (USB VID 0582, PID 00AD) is connected and which
    driver, if any, Windows bound to it. It also reports:
    - its hardware and compatible IDs, which reveal the USB class codes;
    - the MIDI devices Windows exposes;
    - any installed Roland driver packages;
    - the Secure Boot and Memory Integrity state.

    Nothing is sent to the synth and nothing on the system is changed.
    The report is printed and saved to captures/<timestamp>-windows/report.txt.

.PARAMETER OutDir
    Folder that receives the capture. Defaults to the repository's captures/ folder.
#>
[CmdletBinding()]
param(
    [string]$OutDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'captures')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$VidPid = 'VID_0582&PID_00AD'

function Get-PropertyValue([string]$InstanceId, [string]$Key) {
    $property = Get-PnpDeviceProperty -InstanceId $InstanceId -KeyName $Key -ErrorAction SilentlyContinue
    # Properties a driverless device does not have come back without a Data member.
    if ($property -and $property.PSObject.Properties['Data']) { $property.Data } else { $null }
}

function Get-DeviceDetails($Device) {
    $id = $Device.InstanceId
    "Instance ID:     $id"
    "Name:            $($Device.FriendlyName)"
    "Bus description: $(Get-PropertyValue $id 'DEVPKEY_Device_BusReportedDeviceDesc')"
    "Status:          $($Device.Status)"
    "Class:           $($Device.Class)"
    "Problem code:    $(Get-PropertyValue $id 'DEVPKEY_Device_ProblemCode')"
    "Driver service:  $(Get-PropertyValue $id 'DEVPKEY_Device_Service')"
    "Driver INF:      $(Get-PropertyValue $id 'DEVPKEY_Device_DriverInfPath')"
    "Hardware IDs:    $((Get-PropertyValue $id 'DEVPKEY_Device_HardwareIds') -join ', ')"
    "Compatible IDs:  $((Get-PropertyValue $id 'DEVPKEY_Device_CompatibleIds') -join ', ')"
    ''
}

function Get-MidiDeviceNames {
    if (-not ('Sh201Discovery.WinMm' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace Sh201Discovery {
    public static class WinMm {
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct MidiInCaps {
            public ushort Mid; public ushort Pid; public uint DriverVersion;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
            public uint Support;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct MidiOutCaps {
            public ushort Mid; public ushort Pid; public uint DriverVersion;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
            public ushort Technology; public ushort Voices; public ushort Notes; public ushort ChannelMask;
            public uint Support;
        }

        [DllImport("winmm.dll")] static extern uint midiInGetNumDevs();
        [DllImport("winmm.dll")] static extern uint midiOutGetNumDevs();
        [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
        static extern uint midiInGetDevCapsW(UIntPtr id, out MidiInCaps caps, uint size);
        [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
        static extern uint midiOutGetDevCapsW(UIntPtr id, out MidiOutCaps caps, uint size);

        public static List<string> Inputs() {
            var names = new List<string>();
            for (uint i = 0; i < midiInGetNumDevs(); i++) {
                MidiInCaps caps;
                if (midiInGetDevCapsW(new UIntPtr(i), out caps, (uint)Marshal.SizeOf(typeof(MidiInCaps))) == 0) {
                    names.Add(caps.Name);
                }
            }
            return names;
        }

        public static List<string> Outputs() {
            var names = new List<string>();
            for (uint i = 0; i < midiOutGetNumDevs(); i++) {
                MidiOutCaps caps;
                if (midiOutGetDevCapsW(new UIntPtr(i), out caps, (uint)Marshal.SizeOf(typeof(MidiOutCaps))) == 0) {
                    names.Add(caps.Name);
                }
            }
            return names;
        }
    }
}
'@
    }
    [pscustomobject]@{
        Inputs  = [Sh201Discovery.WinMm]::Inputs()
        Outputs = [Sh201Discovery.WinMm]::Outputs()
    }
}

function Get-DiscoveryReport {
    '=== System ==='
    $os = Get-CimInstance Win32_OperatingSystem
    "Windows: $($os.Caption) (build $($os.BuildNumber))"

    $secureBootKey = Get-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' -ErrorAction SilentlyContinue
    $secureBoot = if ($secureBootKey -and $secureBootKey.PSObject.Properties['UEFISecureBootEnabled']) {
        if ($secureBootKey.UEFISecureBootEnabled -eq 1) { 'on' } else { 'off' }
    } else { 'unknown' }
    "Secure Boot: $secureBoot"

    $deviceGuard = Get-CimInstance -Namespace 'root\Microsoft\Windows\DeviceGuard' -ClassName Win32_DeviceGuard -ErrorAction SilentlyContinue
    $memoryIntegrity = if ($deviceGuard -and ($deviceGuard.SecurityServicesRunning -contains 2)) { 'on' } else { 'off or unknown' }
    "Memory Integrity: $memoryIntegrity"

    ''
    '=== SH-201 (USB VID 0582, PID 00AD) ==='
    $devices = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like "*$VidPid*" })
    if ($devices.Count -eq 0) {
        'SH-201 not found. Check the USB cable and that the synth is switched on, then run this script again.'
        ''
    } else {
        foreach ($device in $devices) { Get-DeviceDetails $device }
    }

    '=== MIDI devices visible to Windows (WinMM) ==='
    try {
        $midi = Get-MidiDeviceNames
        "Inputs:  $(if ($midi.Inputs.Count -gt 0) { $midi.Inputs -join '; ' } else { '(none)' })"
        "Outputs: $(if ($midi.Outputs.Count -gt 0) { $midi.Outputs -join '; ' } else { '(none)' })"
    } catch {
        "Could not list MIDI devices: $($_.Exception.Message)"
    }

    ''
    '=== Audio endpoints mentioning the SH-201 ==='
    $endpoints = @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.FriendlyName -match 'SH-?201' })
    if ($endpoints.Count -gt 0) { $endpoints | ForEach-Object { "$($_.FriendlyName) [$($_.Status)]" } } else { '(none)' }

    ''
    '=== Installed Roland driver packages ==='
    try {
        $blocks = ((pnputil /enum-drivers) -join "`n") -split "`n\s*`n"
        $roland = @($blocks | Where-Object { $_ -match 'Roland' })
        if ($roland.Count -gt 0) { $roland } else { '(none)' }
    } catch {
        "Could not list driver packages: $($_.Exception.Message)"
    }
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$captureDir = Join-Path $OutDir "$stamp-windows"
New-Item -ItemType Directory -Force -Path $captureDir | Out-Null
$reportPath = Join-Path $captureDir 'report.txt'

Get-DiscoveryReport | Tee-Object -FilePath $reportPath
''
"Report saved to $reportPath"
