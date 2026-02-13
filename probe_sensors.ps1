Write-Host "--- Win32_PerfFormattedData_Counters_ThermalZoneInformation ---"
try { Get-CimInstance -ClassName Win32_PerfFormattedData_Counters_ThermalZoneInformation | ForEach-Object { "$($_.Name): $($_.Temperature)" } } catch { Write-Host "Error: $_" }

Write-Host "`n--- MSAcpi_ThermalZoneTemperature ---"
try { Get-WmiObject -Namespace root/wmi -Class MSAcpi_ThermalZoneTemperature | ForEach-Object { "$($_.InstanceName): $($_.CurrentTemperature)" } } catch { Write-Host "Error: $_" }

Write-Host "`n--- Win32_Processor ---"
try { Get-CimInstance -ClassName Win32_Processor | ForEach-Object { "$($_.Name): $($_.Temperature)" } } catch { Write-Host "Error: $_" }

Write-Host "`n--- OHM (Sensor) ---"
try { Get-CimInstance -Namespace root/OpenHardwareMonitor -ClassName Sensor | Where-Object { $_.SensorType -eq 'Temperature' } | ForEach-Object { "$($_.Name): $($_.Value)" } } catch { Write-Host "Not found" }

Write-Host "`n--- LHM (Sensor) ---"
try { Get-CimInstance -Namespace root/LibreHardwareMonitor -ClassName Sensor | Where-Object { $_.SensorType -eq 'Temperature' } | ForEach-Object { "$($_.Name): $($_.Value)" } } catch { Write-Host "Not found" }
