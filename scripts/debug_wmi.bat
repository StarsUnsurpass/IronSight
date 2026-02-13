@echo off
echo Attempting to run WmiProbe.exe as Administrator...
powershell -Command "Start-Process -FilePath '%~dp0WmiProbe.exe' -Verb RunAs -Wait"
echo.
echo If a window opened and closed, check if output was generated.
echo To see the output, we will run it in a new window that stays open.
powershell -Command "Start-Process -FilePath 'cmd.exe' -ArgumentList '/k %~dp0WmiProbe.exe' -Verb RunAs"
pause
