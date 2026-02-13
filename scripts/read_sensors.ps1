# LibreHardwareMonitor Sensor Reader
# Uses inline C# compilation to load LHM library

param(
    [string]$LhmDir = $PSScriptRoot
)

$ErrorActionPreference = "Stop"

# Find all LHM DLLs
$lhmDll = Get-ChildItem -Path $LhmDir -Filter "LibreHardwareMonitorLib.dll" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $lhmDll) {
    # Try common paths
    $searchPaths = @(
        "$env:ProgramFiles\LibreHardwareMonitor",
        "$env:LOCALAPPDATA\Programs\LibreHardwareMonitor",
        "C:\Program Files\LibreHardwareMonitor"
    )
    foreach ($path in $searchPaths) {
        $testPath = Join-Path $path "LibreHardwareMonitorLib.dll"
        if (Test-Path $testPath) {
            $lhmDll = Get-Item $testPath
            $LhmDir = $path
            break
        }
    }
}

$sensors = @{
    temperatures = @{}
    fans = @{}
}

# Method 1: WMI - check LHM WMI namespace
$wmiSuccess = $false
foreach ($ns in @("root/LibreHardwareMonitor", "root/OpenHardwareMonitor")) {
    try {
        $wmiSensors = Get-CimInstance -Namespace $ns -ClassName "Sensor" -ErrorAction Stop
        foreach ($sensor in $wmiSensors) {
            if ($sensor.SensorType -eq "Temperature" -and $sensor.Value -gt 0) {
                $name = "$($sensor.Parent) - $($sensor.Name)"
                $sensors.temperatures[$name] = [math]::Round($sensor.Value, 1)
            }
            elseif ($sensor.SensorType -eq "Fan" -and $sensor.Value -gt 0) {
                $name = "$($sensor.Parent) - $($sensor.Name)"
                $sensors.fans[$name] = [int]$sensor.Value
            }
        }
        $wmiSuccess = $true
        break
    } catch {}
}

# Method 2: Try LHM HTTP API
if (-not $wmiSuccess) {
    foreach ($port in @(8085, 8086, 55555)) {
        try {
            $response = Invoke-RestMethod -Uri "http://localhost:$port/data.json" -TimeoutSec 2 -UseBasicParsing -ErrorAction Stop
            if ($response) {
                # Parse LHM JSON structure recursively
                function Parse-LhmNode($node, $prefix) {
                    if ($node.Children) {
                        foreach ($child in $node.Children) {
                            Parse-LhmNode $child "$prefix - $($node.Text)"
                        }
                    }
                    if ($node.Text -match "Temperature" -and $node.Value -match "(\d+\.?\d*)") {
                        $sensors.temperatures["$prefix - $($node.Text)"] = [float]$matches[1]
                    }
                    if ($node.Text -match "Fan" -and $node.Value -match "(\d+)") {
                        $sensors.fans["$prefix - $($node.Text)"] = [int]$matches[1]
                    }
                }
                Parse-LhmNode $response ""
                break
            }
        } catch {}
    }
}

# Method 3: Basic WMI thermal zones
try {
    $thermalZones = Get-CimInstance -Namespace "root/WMI" -ClassName "MSAcpi_ThermalZoneTemperature" -ErrorAction SilentlyContinue
    foreach ($zone in $thermalZones) {
        if ($zone.CurrentTemperature) {
            $tempC = [math]::Round(($zone.CurrentTemperature / 10) - 273.15, 1)
            if ($tempC -gt 0 -and $tempC -lt 150) {
                $name = "ACPI: $($zone.InstanceName -replace '_.*$', '')"
                if (-not $sensors.temperatures.ContainsKey($name)) {
                    $sensors.temperatures[$name] = $tempC
                }
            }
        }
    }
} catch {}

# Method 4: Performance counters thermal
try {
    $perfData = Get-CimInstance -Namespace "root/CIMV2" -ClassName "Win32_PerfFormattedData_Counters_ThermalZoneInformation" -ErrorAction SilentlyContinue
    foreach ($item in $perfData) {
        if ($item.Temperature -and $item.Temperature -gt 273) {
            $tempC = [math]::Round($item.Temperature - 273.15, 1)
            if ($tempC -gt 0 -and $tempC -lt 150) {
                $name = "Thermal: $($item.Name)"
                if (-not $sensors.temperatures.ContainsKey($name)) {
                    $sensors.temperatures[$name] = $tempC
                }
            }
        }
    }
} catch {}

$sensors | ConvertTo-Json -Compress
