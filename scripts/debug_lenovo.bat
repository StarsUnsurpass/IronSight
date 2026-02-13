@echo off
echo Attempting to run LenovoWatcher.exe as Administrator...
powershell -Command "Start-Process -FilePath '%~dp0LenovoWatcher.exe' -Verb RunAs -Wait"
echo.
echo If it closed immediately, run this manually in Admin terminal.
powershell -Command "Start-Process -FilePath 'cmd.exe' -ArgumentList '/k %~dp0LenovoWatcher.exe' -Verb RunAs"
pause
